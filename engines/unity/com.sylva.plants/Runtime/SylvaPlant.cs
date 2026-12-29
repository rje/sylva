using System.Collections.Generic;
using UnityEngine;
using UnityEngine.Rendering;

namespace Sylva
{
    /// <summary>Draws the placed parts of a full plant with GPU instancing. The trunk beside it is an ordinary mesh.</summary>
    [ExecuteAlways]
    public sealed class SylvaPlant : MonoBehaviour
    {
        /// <summary>RenderMeshInstanced takes no more in one call while shaders need both matrices.</summary>
        const int PerCall = 511;
        static readonly int Sky = Shader.PropertyToID("_SylvaPartSky");
        static readonly int Tint = Shader.PropertyToID("_SylvaPartTint");
        static readonly int Wind = Shader.PropertyToID("_SylvaPartWind");
        static readonly int ToWorld = Shader.PropertyToID("_SylvaPlantToWorld");
        static readonly int ToPlant = Shader.PropertyToID("_SylvaWorldToPlant");

        public SylvaParts source;

        struct Call
        {
            public RenderParams look;
            public Mesh mesh;
            public int submesh;
            public Matrix4x4[] places;
        }

        readonly List<Call> calls = new();
        Matrix4x4 placed;
        SylvaParts placedSource;
        int placedLayer;

        // Before each camera and not in Update, so that the Scene view and Camera.Render, which run without a frame, show the parts too.
        void OnEnable() => RenderPipelineManager.beginCameraRendering += Draw;

        void OnDisable() => RenderPipelineManager.beginCameraRendering -= Draw;

        void Draw(ScriptableRenderContext _, Camera camera)
        {
            if (source == null || camera.cameraType == CameraType.Preview || (camera.cullingMask & (1 << gameObject.layer)) == 0)
                return;
            if (placedSource != source || placed != transform.localToWorldMatrix || placedLayer != gameObject.layer)
                Place();
            foreach (var call in calls)
            {
                var look = call.look;
                look.camera = camera;
                Graphics.RenderMeshInstanced(look, call.mesh, call.submesh, call.places);
            }
        }

        void Place()
        {
            calls.Clear();
            (placed, placedSource, placedLayer) = (transform.localToWorldMatrix, source, gameObject.layer);
            var bounds = GeometryUtility.CalculateBounds(Corners(source.bounds), placed);
            foreach (var part in source.parts)
            {
                for (var start = 0; start < part.places.Length; start += PerCall)
                {
                    var places = new Matrix4x4[Mathf.Min(PerCall, part.places.Length - start)];
                    var sky = new Vector4[PerCall];
                    var tint = new Vector4[PerCall];
                    var wind = new Vector4[PerCall];
                    for (var i = 0; i < places.Length; i++)
                    {
                        places[i] = placed * part.places[start + i];
                        if (part.tint.Length > 0)
                            tint[i] = part.tint[start + i];
                        if (part.wind.Length > 0)
                            wind[i] = part.wind[start + i];
                        if (part.sky.Length == 0)
                            continue;
                        var open = part.sky[start + i];
                        Vector3 toward = transform.rotation * (Vector3)open;
                        sky[i] = new Vector4(toward.x, toward.y, toward.z, open.w);
                    }
                    var properties = new MaterialPropertyBlock();
                    properties.SetVectorArray(Sky, sky);
                    properties.SetVectorArray(Tint, tint);
                    properties.SetVectorArray(Wind, wind);
                    properties.SetMatrix(ToWorld, placed);
                    properties.SetMatrix(ToPlant, placed.inverse);
                    for (var s = 0; s < part.materials.Length; s++)
                    {
                        var look = new RenderParams(part.materials[s])
                        {
                            layer = placedLayer,
                            matProps = properties,
                            worldBounds = bounds,
                            shadowCastingMode = ShadowCastingMode.On,
                            receiveShadows = true,
                            lightProbeUsage = LightProbeUsage.Off, // Then the shader gets the scene's ambient light.
                        };
                        calls.Add(new Call { look = look, mesh = part.mesh, submesh = s, places = places });
                    }
                }
            }
        }

        static Vector3[] Corners(Bounds b)
        {
            var corners = new Vector3[8];
            for (var i = 0; i < 8; i++)
                corners[i] = b.center + Vector3.Scale(b.extents, new Vector3((i & 1) * 2 - 1, (i & 2) - 1, (i & 4) / 2 - 1));
            return corners;
        }
    }
}
