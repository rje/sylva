using UnityEngine;
using UnityEngine.Rendering;

namespace Sylva
{
    /// <summary>
    /// The wind over all Sylva plants: it blows along the blue arrow of this object. Without one in the scene there is a light wind along x.
    /// </summary>
    [ExecuteAlways, DisallowMultipleComponent, AddComponentMenu("Sylva/Sylva Wind")]
    public sealed class SylvaWind : MonoBehaviour
    {
        /// <summary>The shaders wrap their clock here without a jump.</summary>
        const double Wrap = 1024;
        static readonly int Wind = Shader.PropertyToID("_SylvaWind");
        static readonly int View = Shader.PropertyToID("_SylvaWindView");
        static readonly int Clock = Shader.PropertyToID("_SylvaWindTime");
        static SylvaWind active;

        [Tooltip("Metres per second, averaged over some minutes; gusts come on top. 0 calm, 3 light breeze, 9 fresh, 17 gale.")]
        [Range(0, 30)] public float speed = 5;

        /// <summary>Holds all plants at this second. For pictures that must come out the same.</summary>
        public static float? Moment { get; set; }

        void OnEnable() => active = this;

        void OnDisable()
        {
            if (active == this)
                active = null;
        }

#if UNITY_EDITOR
        [UnityEditor.InitializeOnLoadMethod]
#endif
        [RuntimeInitializeOnLoadMethod(RuntimeInitializeLoadType.SubsystemRegistration)]
        static void Hook()
        {
            RenderPipelineManager.beginCameraRendering -= Blow;
            RenderPipelineManager.beginCameraRendering += Blow;
        }

        // For each camera, because limbs, twigs and leaves come to rest one after the other as a plant gets smaller in its picture.
        static void Blow(ScriptableRenderContext _, Camera camera)
        {
            var toward = active ? Vector3.ProjectOnPlane(active.transform.forward, Vector3.up) : Vector3.right;
            toward = toward.sqrMagnitude > 1e-6f ? toward.normalized : Vector3.right;
            Shader.SetGlobalVector(Wind, new Vector4(toward.x, 0, toward.z, active ? active.speed : 5));

            var eye = camera.transform.position;
            // As the LODGroup measures it, so that motion fades where the levels change.
            var share = camera.orthographic ? -0.5f / camera.orthographicSize : 0.5f / Mathf.Tan(camera.fieldOfView * Mathf.Deg2Rad / 2);
            Shader.SetGlobalVector(View, new Vector4(eye.x, eye.y, eye.z, share * QualitySettings.lodBias));

            var now = Application.isPlaying ? Time.timeAsDouble : Time.realtimeSinceStartupAsDouble;
            Shader.SetGlobalFloat(Clock, Moment ?? (float)(now % Wrap));
        }
    }
}
