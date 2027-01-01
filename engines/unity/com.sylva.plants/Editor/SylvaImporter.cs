using System.Collections.Generic;
using System.IO;
using System.Linq;
using Newtonsoft.Json.Linq;
using UnityEditor;
using UnityEngine;

namespace Sylva
{
    /// <summary>
    /// Turns a folder from `sylva build --gltf` into two prefabs: `id`, with levels of detail and the impostor as the last one, and
    /// `id_full`, the whole plant with its parts drawn instanced. Importing again updates the same files.
    /// </summary>
    public sealed class SylvaImporter
    {
        readonly string from, to, id;
        readonly JObject manifest;
        readonly SylvaParts store;
        readonly Dictionary<string, Material> materials = new();
        /// <summary>The limbs that move in the wind, or null for a plant that stands still.</summary>
        readonly Texture2D limbs;
        /// <summary>What a leaf passes, as a multiple of its colour. The impostor's block does not say it, so it is taken from the leaves.</summary>
        Vector4 through = new(0.8f, 1, 0.4f, 0);

        [MenuItem("Assets/Import Sylva Plant...")]
        static void Menu()
        {
            var folder = EditorUtility.OpenFolderPanel("A folder written by sylva build --gltf", "", "");
            if (folder != "")
                Selection.activeObject = Import(folder).Last();
        }

        /// <summary>Returns the prefabs: the levels, if the plant has any, and the full plant.</summary>
        public static GameObject[] Import(string folder, string into = "Assets/Sylva") => new SylvaImporter(folder, into).Run();

        SylvaImporter(string folder, string into)
        {
            from = folder;
            manifest = JObject.Parse(File.ReadAllText(Path.Combine(folder, "manifest.json")));
            var version = (string)manifest["schema_version"];
            if (version?.StartsWith("2.") != true)
                throw new InvalidDataException($"{folder}: this importer reads manifest 2.x, not {version}");
            id = (string)manifest["species_id"];
            to = $"{into}/{id}";
            Directory.CreateDirectory($"{to}/Textures");
            AssetDatabase.Refresh();
            store = ScriptableObject.CreateInstance<SylvaParts>();
            AssetDatabase.CreateAsset(store, $"{to}/{id}_meshes.asset");
            limbs = Limbs(manifest["wind"]?["rows"] as JArray);
            if (limbs != null)
                AssetDatabase.AddObjectToAsset(limbs, store);
        }

        GameObject[] Run()
        {
            var roots = new List<GameObject>();
            if (File.Exists(Path.Combine(from, $"{id}.gltf")))
                roots.Add(Levels(new SylvaGltf(Path.Combine(from, $"{id}.gltf"))));
            roots.Add(Full(new SylvaGltf(Path.Combine(from, $"{id}_full.gltf"))));
            EditorUtility.SetDirty(store);
            AssetDatabase.SaveAssets();
            var prefabs = roots.Select(r => PrefabUtility.SaveAsPrefabAsset(r, $"{to}/{r.name}.prefab")).ToArray();
            roots.ForEach(Object.DestroyImmediate);
            return prefabs;
        }

        GameObject Levels(SylvaGltf file)
        {
            var root = new GameObject(id);
            var renderers = new List<Renderer>();
            var sizes = new List<float>();
            var share = manifest["lod_max_screen_height_fraction"];
            foreach (var node in file.Levels())
            {
                var mesh = Keep(file.ReadMesh(node, out var used));
                renderers.Add(Child(root, mesh.name, mesh, Materials(file, used)));
                sizes.Add((float)share[mesh.name]);
            }
            if (manifest["impostor"] is JObject impostor)
            {
                var quad = Child(root, "Impostor", Keep(Quad(impostor)), new[] { ImpostorMaterial(impostor) });
                renderers.Add(quad);
                sizes.Add((float)impostor["takes_over_below"]);
            }
            // Sylva names the size below which a level is used, Unity the one below which it no longer is. The last one always is.
            var levels = renderers.Select((r, i) => new LOD(i + 1 < sizes.Count ? sizes[i + 1] : 0, new[] { r })).ToArray();
            var group = root.AddComponent<LODGroup>();
            group.SetLODs(levels);
            // Sylva measures by the plant's height, Unity's own bounds by its largest side.
            group.localReferencePoint = PlantBounds().center;
            group.size = (float)manifest["height_m"];
            Collision(file, root);
            return root;
        }

        GameObject Full(SylvaGltf file)
        {
            var root = new GameObject($"{id}_full");
            var parts = new List<SylvaParts.Part>();
            foreach (var node in file.SceneNodes())
            {
                var mesh = Keep(file.ReadMesh(node, out var used));
                var places = file.Places(node, out var sky, out var tint, out var wind);
                if (places == null)
                    Child(root, mesh.name, mesh, Materials(file, used));
                else
                    parts.Add(new SylvaParts.Part { mesh = mesh, materials = Materials(file, used), places = places, sky = sky, tint = tint, wind = wind });
            }
            store.parts = parts.ToArray();
            store.bounds = Room(PlantBounds());
            root.AddComponent<SylvaPlant>().source = store;
            Collision(file, root);
            return root;
        }

        Bounds PlantBounds()
        {
            var bounds = new Bounds(SylvaGltf.Vector(manifest["bounds_min"]), Vector3.zero);
            bounds.Encapsulate(SylvaGltf.Vector(manifest["bounds_max"]));
            return bounds;
        }

        /// <summary>Room to sway, or Unity would leave out a plant whose crown leans into the picture.</summary>
        Bounds Room(Bounds bounds)
        {
            if (limbs != null)
                bounds.Expand(0.3f * (float)manifest["height_m"]);
            return bounds;
        }

        /// <summary>The table of limbs as a picture of 32-bit floats, 256 groups of four to a row.</summary>
        static Texture2D Limbs(JArray rows)
        {
            if (rows == null || rows.Count == 0)
                return null;
            const int wide = 256;
            var high = (rows.Count / 4 + wide - 1) / wide;
            var numbers = new float[wide * high * 4];
            for (var i = 0; i < rows.Count; i++)
                numbers[i] = (float)rows[i];
            var table = new Texture2D(wide, high, TextureFormat.RGBAFloat, false, true) { name = "Limbs", filterMode = FilterMode.Point, wrapMode = TextureWrapMode.Clamp };
            table.SetPixelData(numbers, 0);
            table.Apply(false);
            return table;
        }

        Mesh Keep(Mesh mesh)
        {
            mesh.bounds = Room(mesh.bounds);
            AssetDatabase.AddObjectToAsset(mesh, store);
            return mesh;
        }

        static MeshRenderer Child(GameObject root, string name, Mesh mesh, Material[] looks)
        {
            var child = new GameObject(name);
            child.transform.SetParent(root.transform, false);
            child.AddComponent<MeshFilter>().sharedMesh = mesh;
            var renderer = child.AddComponent<MeshRenderer>();
            renderer.sharedMaterials = looks;
            return renderer;
        }

        void Collision(SylvaGltf file, GameObject root)
        {
            if ((string)manifest["collision_mesh"] is { } level)
            {
                // A rock, a log or the ground: its own surface is solid. The full file has no levels, and its first mesh is the whole.
                var surfaces = root.GetComponentsInChildren<MeshFilter>();
                var surface = surfaces.FirstOrDefault(f => f.name == level) ?? surfaces.FirstOrDefault();
                if (surface != null)
                    root.AddComponent<MeshCollider>().sharedMesh = surface.sharedMesh;
                return;
            }
            var capsules = file.Extras["collision"];
            if (capsules == null || !capsules.HasValues)
                return;
            var parent = new GameObject("Collision").transform;
            parent.SetParent(root.transform, false);
            foreach (var c in capsules)
            {
                Vector3 a = SylvaGltf.Vector(c["a"]), b = SylvaGltf.Vector(c["b"]);
                var child = new GameObject($"Capsule{parent.childCount}");
                child.transform.SetParent(parent, false);
                child.transform.localPosition = (a + b) / 2;
                child.transform.localRotation = Quaternion.FromToRotation(Vector3.up, b - a);
                var capsule = child.AddComponent<CapsuleCollider>();
                capsule.direction = 1; // Along y.
                capsule.radius = (float)c["radius"];
                capsule.height = (b - a).magnitude + 2 * capsule.radius; // Unity counts the round ends.
            }
        }

        Material[] Materials(SylvaGltf file, int[] used) => used.Select(i => SurfaceMaterial(file, file.Root["materials"][i])).ToArray();

        Material SurfaceMaterial(SylvaGltf file, JToken source)
        {
            var name = (string)source["name"];
            if (materials.TryGetValue(name, out var material))
                return material;
            material = LoadMaterial(name, (bool?)source["doubleSided"] == true ? "Sylva/Leaf" : "Sylva/Bark");
            var pbr = source["pbrMetallicRoughness"];
            var cutout = (string)source["alphaMode"] == "MASK";
            var cutoff = (float?)source["alphaCutoff"] ?? 0.5f;
            var surface = file.Texture(pbr["metallicRoughnessTexture"]);
            var leaf = source["extensions"]?["KHR_materials_diffuse_transmission"];
            var passes = Vector4.zero;
            if (leaf != null)
            {
                if (source["extras"]?["sylva_leaf_through"] is { } t)
                    through = new Vector4((float)t[0], (float)t[1], (float)t[2], 0);
                passes = through;
                // Blue is free, since nothing here is metal. glTF keeps the mask in the alpha of a colour map that this shader has no use for.
                surface = Pack(surface, file.Texture(leaf["diffuseTransmissionTexture"]), 3, 2);
            }
            material.SetTexture("_BaseMap", Texture(file.Texture(pbr["baseColorTexture"]), true, cutout ? cutoff : 0));
            material.SetTexture("_NormalMap", Texture(file.Texture(source["normalTexture"]), false));
            material.SetTexture("_SurfaceMap", Texture(surface, false));
            material.SetVector("_Through", passes);
            material.SetFloat("_Cutoff", cutoff);
            if (cutout)
            {
                material.SetFloat("_AlphaClip", 1);
                material.EnableKeyword("_ALPHATEST_ON");
                material.SetOverrideTag("RenderType", "TransparentCutout");
                material.renderQueue = (int)UnityEngine.Rendering.RenderQueue.AlphaTest;
            }
            return materials[name] = material;
        }

        Material ImpostorMaterial(JObject impostor)
        {
            var maps = impostor["maps"][(string)manifest["season"]] ?? impostor["maps"]["summer"];
            var png = maps["png"];
            var material = LoadMaterial("Impostor", "Sylva/Impostor");
            var surface = (string)png["orm"];
            if (png["transmission"] is { } mask)
                surface = Pack(surface, (string)mask, 0, 2);
            var cutoff = (float)impostor["cutoff"];
            material.SetTexture("_BaseMap", Texture((string)png["colour"], true, cutoff, TextureWrapMode.Clamp));
            material.SetTexture("_NormalMap", Texture(Pack((string)png["normal"], (string)png["depth"], 0, 3), false, 0, TextureWrapMode.Clamp));
            material.SetTexture("_SurfaceMap", Texture(surface, false, 0, TextureWrapMode.Clamp));
            material.SetTexture("_SunMap", Texture((string)png["sun"], false, 0, TextureWrapMode.Clamp));
            JToken c = impostor["center_m"], range = impostor["depth_range_m"];
            material.SetVector("_Sphere", new Vector4((float)c[0], (float)c[1], (float)c[2], (float)impostor["radius_m"]));
            material.SetVector("_DepthRange", new Vector4((float)range[0], (float)range[1], 0, 0));
            material.SetVector("_Through", through);
            material.SetFloat("_Grid", (float)impostor["grid_size"]);
            material.SetFloat("_MaxLevel", (float)impostor["max_level"]);
            material.SetFloat("_Cutoff", cutoff);
            material.SetFloat("_SunRange", (float)impostor["sun_range"]);
            material.SetFloat("_DepthShadow", (float)maps["depth_shadow"]);
            return material;
        }

        /// <summary>The shader places the corners by their texture coordinates; the positions only tell Unity how much room to leave.</summary>
        static Mesh Quad(JObject impostor)
        {
            var centre = SylvaGltf.Vector(impostor["center_m"]);
            var radius = (float)impostor["radius_m"];
            const int steps = 8; // From the foot to the top, for the bend of the trunk.
            var corners = Enumerable.Range(0, 2 * (steps + 1)).Select(i => new Vector2(i % 2 * 2 - 1, i / 2 * 2f / steps - 1)).ToArray();
            return new Mesh
            {
                name = "Impostor",
                vertices = corners.Select(q => centre + (Vector3)q * radius).ToArray(),
                uv = corners,
                triangles = Enumerable.Range(0, steps).SelectMany(i => new[] { 0, 3, 1, 0, 2, 3 }.Select(k => 2 * i + k)).ToArray(),
                bounds = new Bounds(centre, 2 * radius * Vector3.one),
            };
        }

        Material LoadMaterial(string name, string shader)
        {
            var path = $"{to}/{id}_{name}.mat";
            var found = Shader.Find(shader);
            if (found == null)
                throw new FileNotFoundException($"shader {shader} is missing");
            var material = AssetDatabase.LoadAssetAtPath<Material>(path);
            if (material == null)
            {
                material = new Material(found);
                AssetDatabase.CreateAsset(material, path);
            }
            material.shader = found;
            material.enableInstancing = true;
            var middle = (SylvaGltf.Vector(manifest["bounds_min"]) + SylvaGltf.Vector(manifest["bounds_max"])) / 2;
            material.SetTexture("_SylvaRows", limbs);
            material.SetVector("_Middle", new Vector4(-middle.x, middle.y, middle.z, limbs != null ? (float)manifest["height_m"] : 0)); // In Sylva's axes.
            EditorUtility.SetDirty(material);
            return material;
        }

        /// <summary>
        /// Normal maps too are read as plain numbers: Unity's own type for them drops their length, which says how rough the surface
        /// looks from afar. Sylva's bitangent points up the picture, as Unity's does, so no channel is turned round.
        /// </summary>
        Texture2D Texture(string file, bool color, float cutoff = 0, TextureWrapMode wrap = TextureWrapMode.Repeat)
        {
            var path = $"{to}/Textures/{Path.GetFileName(file)}";
            var source = Path.Combine(from, file);
            if (File.Exists(source))
                File.Copy(source, path, true);
            AssetDatabase.ImportAsset(path);
            var importer = (TextureImporter)AssetImporter.GetAtPath(path);
            importer.textureType = TextureImporterType.Default;
            importer.sRGBTexture = color;
            importer.alphaSource = TextureImporterAlphaSource.FromInput;
            importer.alphaIsTransparency = false;
            importer.mipmapEnabled = true;
            importer.mipMapsPreserveCoverage = cutoff > 0;
            if (cutoff > 0)
                importer.alphaTestReferenceValue = cutoff;
            importer.wrapMode = wrap;
            importer.filterMode = FilterMode.Trilinear;
            importer.anisoLevel = wrap == TextureWrapMode.Repeat ? 4 : 1;
            importer.maxTextureSize = 8192;
            importer.textureCompression = TextureImporterCompression.CompressedHQ;
            importer.SaveAndReimport();
            return AssetDatabase.LoadAssetAtPath<Texture2D>(path);
        }

        /// <summary>Puts one channel of `extra` into one of `file`. Returns the name of the new picture, which exists only in the project.</summary>
        string Pack(string file, string extra, int source, int target)
        {
            Texture2D a = Load(file), b = Load(extra);
            Color32[] pixels = a.GetPixels32(), more = b.GetPixels32();
            for (var i = 0; i < pixels.Length; i++)
            {
                int x = i % a.width * b.width / a.width, y = i / a.width * b.height / a.height;
                pixels[i][target] = more[y * b.width + x][source];
            }
            var packed = new Texture2D(a.width, a.height, TextureFormat.RGBA32, false);
            packed.SetPixels32(pixels);
            var name = $"{Path.GetFileNameWithoutExtension(file)}_packed.png";
            File.WriteAllBytes($"{to}/Textures/{name}", packed.EncodeToPNG());
            foreach (var t in new[] { a, b, packed })
                Object.DestroyImmediate(t);
            return name;
        }

        Texture2D Load(string file)
        {
            var picture = new Texture2D(2, 2);
            if (!picture.LoadImage(File.ReadAllBytes(Path.Combine(from, file))))
                throw new InvalidDataException($"{file} is not a picture");
            return picture;
        }
    }
}
