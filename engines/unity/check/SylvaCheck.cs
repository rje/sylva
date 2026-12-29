using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Newtonsoft.Json.Linq;
using Sylva;
using UnityEditor;
using UnityEditor.SceneManagement;
using UnityEngine;
using UnityEngine.Rendering;
using UnityEngine.Rendering.Universal;
using Object = UnityEngine.Object;

/// <summary>Run by check.py: imports the plant in $SYLVA_PLANT and draws Sylva's reference views, in linear light, for check.py to measure.</summary>
public static class SylvaCheck
{
    const int Over = 4; // Samples per pixel and axis, as in Sylva's pictures.

    /// <summary>Sets up the new project. In a run of its own, because textures and shaders depend on the colour space.</summary>
    public static void Prepare()
    {
        PlayerSettings.colorSpace = ColorSpace.Linear;
        var renderer = ScriptableObject.CreateInstance<UniversalRendererData>();
        renderer.postProcessData = AssetDatabase.LoadAssetAtPath<PostProcessData>($"{UniversalRenderPipelineAsset.packagePath}/Runtime/Data/PostProcessData.asset");
        AssetDatabase.CreateAsset(renderer, "Assets/Renderer.asset");
        ResourceReloader.ReloadAllNullIn(renderer, UniversalRenderPipelineAsset.packagePath);
        renderer.intermediateTextureMode = IntermediateTextureMode.Auto;
        var pipeline = UniversalRenderPipelineAsset.Create(renderer);
        pipeline.supportsHDR = true;
        pipeline.msaaSampleCount = 1;
        pipeline.mainLightShadowmapResolution = 8192;
        pipeline.shadowCascadeCount = 1;
        AssetDatabase.CreateAsset(pipeline, "Assets/Pipeline.asset");
        GraphicsSettings.defaultRenderPipeline = pipeline;
        for (var i = 0; i < QualitySettings.names.Length; i++)
        {
            QualitySettings.SetQualityLevel(i, false);
            QualitySettings.renderPipeline = pipeline;
        }
        AssetDatabase.SaveAssets();
    }

    public static void Run()
    {
        var folder = Environment.GetEnvironmentVariable("SYLVA_PLANT");
        var reference = Path.Combine(folder, "reference");
        var problems = new List<string>();
        var manifest = JObject.Parse(File.ReadAllText(Path.Combine(folder, "manifest.json")));
        var doc = JObject.Parse(File.ReadAllText(Path.Combine(reference, "views.json")));

        ShaderUtil.allowAsyncCompilation = false;
        EditorSceneManager.NewScene(NewSceneSetup.EmptyScene, NewSceneMode.Single);
        var prefabs = SylvaImporter.Import(folder);
        var full = (GameObject)PrefabUtility.InstantiatePrefab(prefabs.Last());
        var levels = prefabs.Length > 1 ? (GameObject)PrefabUtility.InstantiatePrefab(prefabs[0]) : null;

        var parts = full.GetComponent<SylvaPlant>().source.parts.Sum(p => p.places.Length);
        if (parts != (int)manifest["instance_count"])
            problems.Add($"{parts} of {manifest["instance_count"]} parts placed");
        if (levels != null)
        {
            var expected = ((JObject)manifest["lod_max_screen_height_fraction"]).Count;
            var got = levels.GetComponent<LODGroup>().lodCount;
            if (got != expected)
                problems.Add($"{got} of {expected} levels");
        }
        var capsules = full.GetComponentsInChildren<CapsuleCollider>().Length;

        var to = doc["light"]["to_sun"];
        var sun = Rgb(doc["light"]["sun"]);
        var light = new GameObject("Sun").AddComponent<Light>();
        light.type = LightType.Directional;
        light.transform.rotation = Quaternion.LookRotation(-SylvaVector(to));
        light.intensity = Mathf.Max(sun.x, sun.y, sun.z);
        light.color = new Color(sun.x / light.intensity, sun.y / light.intensity, sun.z / light.intensity).gamma;
        light.shadows = LightShadows.Hard;
        Vector3 up = Rgb(doc["light"]["sky_up"]), down = Rgb(doc["light"]["sky_down"]);
        var sky = new SphericalHarmonicsL2();
        for (var c = 0; c < 3; c++)
        {
            sky[c, 0] = (up[c] + down[c]) / 2;
            sky[c, 1] = (up[c] - down[c]) / 2;
        }
        RenderSettings.ambientMode = AmbientMode.Custom;
        RenderSettings.ambientProbe = sky;
        RenderSettings.fog = false;

        // Sylva's reference pictures show the plant at rest. $SYLVA_WIND, "speed,second", is for pictures that do not.
        var blow = (Environment.GetEnvironmentVariable("SYLVA_WIND") ?? "0,0").Split(',').Select(n => float.Parse(n, System.Globalization.CultureInfo.InvariantCulture)).ToArray();
        var wind = new GameObject("Wind").AddComponent<SylvaWind>();
        wind.transform.rotation = Quaternion.LookRotation(Vector3.left); // Sylva's +x.
        wind.speed = blow[0];
        SylvaWind.Moment = blow[1];
        QualitySettings.lodBias = 1; // As Sylva switches levels, and with them the motion of twigs and limbs.

        var size = (int)doc["size"];
        var target = Target(size * Over);
        var kinds = new List<string>();
        if (levels != null)
        {
            Object.DestroyImmediate(levels.GetComponent<LODGroup>()); // Which level is drawn is up to the check.
            Draw("levels", "LOD0");
            foreach (var level in new[] { "LOD1", "LOD2", "LOD3" }.Where(l => levels.transform.Find(l) != null))
                Draw(level.ToLowerInvariant(), level);
            if (levels.transform.Find("Impostor") != null)
                Draw("impostor", "Impostor");
        }
        Draw("full", null);

        foreach (var shader in new[] { "Sylva/Leaf", "Sylva/Bark", "Sylva/Impostor" }.Select(Shader.Find))
        {
            if (!shader.isSupported || ShaderUtil.ShaderHasError(shader))
                problems.Add($"{shader.name}: {ShaderUtil.GetShaderMessages(shader).Select(m => m.message).FirstOrDefault() ?? "not supported"}");
        }
        File.WriteAllText(Path.Combine(reference, "unity.json"), new JObject
        {
            ["engine"] = Application.unityVersion,
            ["device"] = SystemInfo.graphicsDeviceType.ToString(),
            ["instances"] = parts,
            ["capsules"] = capsules,
            ["kinds"] = new JArray(kinds),
            ["problems"] = new JArray(problems),
        }.ToString());
        EditorApplication.Exit(0);

        void Draw(string kind, string level)
        {
            kinds.Add(kind);
            full.SetActive(level == null);
            if (levels != null)
            {
                levels.SetActive(level != null);
                foreach (Transform child in levels.transform)
                    child.gameObject.SetActive(child.name == level);
            }
            var bounds = new Bounds(SylvaVector(manifest["bounds_min"]), Vector3.zero);
            bounds.Encapsulate(SylvaVector(manifest["bounds_max"]));
            var radius = bounds.extents.magnitude;
            // The far levels in as few pixels as the plant has where they take over, on a screen of 1080 lines: that decides which mip levels are read.
            var pixels = size * Over;
            if (level != null && level != "LOD0")
            {
                var away = (SylvaVector(doc["views"][0]["eye"]) - SylvaVector(doc["views"][0]["target"])).magnitude;
                var share = bounds.size.y / (2 * away * Mathf.Tan((float)doc["fov_y_deg"] * Mathf.Deg2Rad / 2));
                var taken = ((JObject)manifest["lod_max_screen_height_fraction"]).Properties().First(p => p.Name.Equals(level, StringComparison.OrdinalIgnoreCase));
                pixels = Mathf.Clamp(Mathf.RoundToInt((float)taken.Value * 1080 / share), 16, size * Over);
            }
            if (pixels != target.width)
                target = Target(pixels);
            var camera = new GameObject("Camera").AddComponent<Camera>();
            camera.targetTexture = target;
            camera.clearFlags = CameraClearFlags.SolidColor;
            camera.backgroundColor = Color.clear;
            camera.allowHDR = true;
            camera.allowMSAA = false;
            camera.fieldOfView = (float)doc["fov_y_deg"];
            camera.aspect = 1;
            var views = (JArray)doc["views"];
            for (var k = 0; k < views.Count; k++)
            {
                Vector3 eye = SylvaVector(views[k]["eye"]), centre = SylvaVector(views[k]["target"]);
                camera.transform.position = eye;
                camera.transform.rotation = Quaternion.LookRotation(centre - eye, Vector3.up);
                var distance = (bounds.center - eye).magnitude;
                camera.nearClipPlane = Mathf.Max(0.01f, distance - 1.5f * radius);
                camera.farClipPlane = distance + 1.5f * radius;
                ((UniversalRenderPipelineAsset)GraphicsSettings.currentRenderPipeline).shadowDistance = 1.3f * (distance + radius);
                foreach (var part in new[] { "lit", "sky" })
                {
                    light.enabled = part == "lit";
                    if (k == 0)
                        camera.Render(); // Thrown away: a first picture can still lack textures or shaders.
                    camera.Render();
                    Save($"unity_{kind}_{part}_{k}.f32");
                }
            }
            Object.DestroyImmediate(camera.gameObject);
        }

        // Rows from the top, colour times coverage and coverage, averaged down to the size of Sylva's picture.
        void Save(string name)
        {
            var picture = new Texture2D(target.width, target.height, TextureFormat.RGBAFloat, false, true);
            RenderTexture.active = target;
            picture.ReadPixels(new Rect(0, 0, target.width, target.height), 0, 0, false);
            RenderTexture.active = null;
            var from = picture.GetPixelData<float>(0);
            var mean = new float[size * size * 4];
            for (var y = 0; y < size * Over; y++)
            for (var x = 0; x < size * Over; x++)
            {
                int at = (y * target.height / (size * Over) * target.width + x * target.width / (size * Over)) * 4;
                var into = ((size - 1 - y / Over) * size + x / Over) * 4;
                for (var c = 0; c < 4; c++)
                    mean[into + c] += from[at + c] / (Over * Over);
            }
            var bytes = new byte[mean.Length * sizeof(float)];
            Buffer.BlockCopy(mean, 0, bytes, 0, bytes.Length);
            File.WriteAllBytes(Path.Combine(reference, name), bytes);
            Object.DestroyImmediate(picture);
        }
    }

    static RenderTexture Target(int pixels) => new(pixels, pixels, 32, RenderTextureFormat.ARGBFloat, RenderTextureReadWrite.Linear);

    static Vector3 Rgb(JToken v) => new((float)v[0], (float)v[1], (float)v[2]);

    /// <summary>From Sylva's axes to Unity's.</summary>
    static Vector3 SylvaVector(JToken v) => Vector3.Scale(Rgb(v), new Vector3(-1, 1, 1));
}
