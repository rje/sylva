using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using Newtonsoft.Json.Linq;
using UnityEngine;
using UnityEngine.Rendering;

namespace Sylva
{
    /// <summary>
    /// Reads the glTF files that Sylva writes, and only those: one .bin, tightly packed. glTF looks along +z with x to the left, Unity
    /// with x to the right, so x changes its sign, and with it the winding of triangles and the sign of the bitangent.
    /// </summary>
    sealed class SylvaGltf
    {
        public readonly JObject Root;
        readonly byte[] bin;

        public SylvaGltf(string path)
        {
            Root = JObject.Parse(File.ReadAllText(path));
            if (((string)Root["asset"]["generator"])?.StartsWith("Sylva ") != true)
                throw new InvalidDataException($"{path} was not written by Sylva");
            bin = File.ReadAllBytes(Path.Combine(Path.GetDirectoryName(path), (string)Root["buffers"][0]["uri"]));
        }

        public JToken Extras => Root["scenes"][0]["extras"]["sylva"];

        /// <summary>The level in the scene, then those that MSFT_lod names.</summary>
        public IEnumerable<JToken> Levels()
        {
            var first = Root["nodes"][(int)Root["scenes"][0]["nodes"][0]];
            var others = first["extensions"]?["MSFT_lod"]?["ids"] ?? new JArray();
            return others.Select(id => Root["nodes"][(int)id]).Prepend(first);
        }

        public IEnumerable<JToken> SceneNodes() => Root["scenes"][0]["nodes"].Select(id => Root["nodes"][(int)id]);

        public string Texture(JToken info) => (string)Root["images"][(int)Root["textures"][(int)info["index"]]["source"]]["uri"];

        public static Vector3 Flip(Vector3 v) => new(-v.x, v.y, v.z);

        public static Vector3 Vector(JToken v) => Flip(new Vector3((float)v[0], (float)v[1], (float)v[2]));

        T[] Read<T>(JToken accessor) where T : struct
        {
            var a = Root["accessors"][(int)accessor];
            var view = Root["bufferViews"][(int)a["bufferView"]];
            var bytes = bin.AsSpan((int?)view["byteOffset"] ?? 0, (int)view["byteLength"]);
            var values = MemoryMarshal.Cast<byte, T>(bytes).ToArray();
            if (values.Length != (int)a["count"] || view["byteStride"] != null)
                throw new InvalidDataException($"accessor {accessor} is not packed as expected");
            return values;
        }

        [StructLayout(LayoutKind.Sequential)]
        struct Rgba16
        {
            public ushort r, g, b, a;
        }

        [StructLayout(LayoutKind.Sequential)]
        struct Vertex
        {
            public Vector3 position, normal;
            public Vector4 tangent;
            public Rgba16 color;
            public Vector2 uv, sky;
            public Rg16 carry, fine;
        }

        [StructLayout(LayoutKind.Sequential)]
        struct Rg16
        {
            public ushort r, g;
        }

        static readonly VertexAttributeDescriptor[] Layout =
        {
            new(VertexAttribute.Position, VertexAttributeFormat.Float32, 3),
            new(VertexAttribute.Normal, VertexAttributeFormat.Float32, 3),
            new(VertexAttribute.Tangent, VertexAttributeFormat.Float32, 4),
            new(VertexAttribute.Color, VertexAttributeFormat.UNorm16, 4),
            new(VertexAttribute.TexCoord0, VertexAttributeFormat.Float32, 2),
            new(VertexAttribute.TexCoord1, VertexAttributeFormat.Float32, 2),
            new(VertexAttribute.TexCoord2, VertexAttributeFormat.UNorm16, 2),
            new(VertexAttribute.TexCoord3, VertexAttributeFormat.UNorm16, 2),
        };

        /// <summary>The mesh of a node, one submesh for each material.</summary>
        public Mesh ReadMesh(JToken node, out int[] materials)
        {
            var source = Root["meshes"][(int)node["mesh"]];
            var vertices = new List<Vertex>();
            var submeshes = new List<int[]>();
            materials = source["primitives"].Select(p => (int)p["material"]).ToArray();
            foreach (var primitive in source["primitives"])
            {
                var at = primitive["attributes"];
                var positions = Read<Vector3>(at["POSITION"]);
                var normals = Read<Vector3>(at["NORMAL"]);
                var tangents = Read<Vector4>(at["TANGENT"]);
                var colors = Read<Rgba16>(at["COLOR_0"]);
                var uvs = Read<Vector2>(at["TEXCOORD_0"]);
                // Not measured means open. Unity would hand zeros to the shader, which means buried.
                var sky = at["TEXCOORD_1"] is { } open ? Read<Vector2>(open) : null;
                // What the wind does. A mesh without it hangs on the foot of the first limb, which never moves.
                var carry = at["TEXCOORD_2"] is { } limb ? Read<Rg16>(limb) : null;
                var fine = at["TEXCOORD_3"] is { } leaf ? Read<Rg16>(leaf) : null;
                var triangles = Read<int>(primitive["indices"]);
                for (var i = 0; i < triangles.Length; i += 3)
                {
                    (triangles[i + 1], triangles[i + 2]) = (triangles[i + 2] + vertices.Count, triangles[i + 1] + vertices.Count);
                    triangles[i] += vertices.Count;
                }
                submeshes.Add(triangles);
                for (var i = 0; i < positions.Length; i++)
                {
                    var t = tangents[i];
                    vertices.Add(new Vertex
                    {
                        position = Flip(positions[i]),
                        normal = Flip(normals[i]),
                        tangent = new Vector4(-t.x, t.y, t.z, -t.w),
                        color = colors[i],
                        uv = new Vector2(uvs[i].x, 1 - uvs[i].y),
                        sky = sky != null ? sky[i] : Vector2.one,
                        carry = carry != null ? carry[i] : default,
                        fine = fine != null ? fine[i] : default,
                    });
                }
            }
            var mesh = new Mesh { name = (string)source["name"] };
            mesh.SetVertexBufferParams(vertices.Count, Layout);
            mesh.SetVertexBufferData(vertices, 0, 0, vertices.Count);
            mesh.indexFormat = vertices.Count > 65535 ? IndexFormat.UInt32 : IndexFormat.UInt16;
            mesh.subMeshCount = submeshes.Count;
            for (var i = 0; i < submeshes.Count; i++)
                mesh.SetIndices(submeshes[i], MeshTopology.Triangles, i);
            mesh.RecalculateBounds();
            return mesh;
        }

        /// <summary>Where the copies of a node are, the open sky around each, its own shade of colour and what carries it in the wind, as <see cref="SylvaParts"/> keeps it. Null without instancing.</summary>
        public Matrix4x4[] Places(JToken node, out Vector4[] sky, out Vector4[] tint, out Vector4[] wind)
        {
            sky = tint = wind = Array.Empty<Vector4>();
            var at = node["extensions"]?["EXT_mesh_gpu_instancing"]?["attributes"];
            if (at == null)
                return null;
            var positions = Read<Vector3>(at["TRANSLATION"]);
            var turns = Read<Quaternion>(at["ROTATION"]);
            var sizes = Read<Vector3>(at["SCALE"]);
            if (at["_SKY"] is { } open)
                sky = Read<Vector4>(open).Select(s => new Vector4(-s.x, s.y, s.z, s.w - 1)).ToArray();
            if (at["_TINT"] is { } shade)
                tint = Read<Vector4>(shade).Select(s => new Vector4(s.x - 1, s.y - 1, s.z - 1, 0)).ToArray();
            if (at["_WIND"] is { } held)
                wind = Read<Vector4>(held).Select(h => new Vector4(h.x + 1, h.y, h.z, h.w)).ToArray();
            var places = new Matrix4x4[positions.Length];
            for (var i = 0; i < places.Length; i++)
            {
                var q = turns[i];
                places[i] = Matrix4x4.TRS(Flip(positions[i]), new Quaternion(q.x, -q.y, -q.z, q.w), sizes[i]);
            }
            return places;
        }
    }
}
