Shader "Sylva/Impostor"
{
    Properties
    {
        [HideInInspector][NoScaleOffset] _SylvaRows("Limbs in the wind", 2D) = "black" {}
        [HideInInspector] _Middle("Middle and height of the plant, 0 if it stands still", Vector) = (0, 0, 0, 0)
        [NoScaleOffset] _BaseMap("Colour and coverage", 2D) = "white" {}
        [NoScaleOffset] _NormalMap("Normal and depth", 2D) = "bump" {}
        [NoScaleOffset] _SurfaceMap("Occlusion, roughness, transmission", 2D) = "white" {}
        [NoScaleOffset] _SunMap("Sunlight that arrives", 2D) = "white" {}
        _Through("Light passed, times the colour", Vector) = (0.8, 1.0, 0.4, 0)
        _Sphere("Centre and radius, in Sylva's axes", Vector) = (0, 0, 0, 1)
        _DepthRange("What 0 and 1 in the depth map stand for", Vector) = (-1, 1, 0, 0)
        _Grid("Tiles each way", Float) = 8
        _MaxLevel("Smallest mip level used", Float) = 4
        _Cutoff("Cut-off", Range(0, 1)) = 0.5
        _SunRange("Range of the sun map", Float) = 2
        _DepthShadow("Share of the shadow that comes from the depth map", Range(0, 1)) = 0
    }

    SubShader
    {
        Tags { "RenderPipeline" = "UniversalPipeline" "RenderType" = "TransparentCutout" "Queue" = "AlphaTest" "DisableBatching" = "True" }

        Pass
        {
            // Forward in every renderer: the light through leaves has no place in URP's G-buffer.
            Name "Forward"
            Tags { "LightMode" = "UniversalForwardOnly" }
            Cull Off

            HLSLPROGRAM
            #pragma target 4.5
            #pragma vertex Vert
            #pragma fragment FragLit
            #pragma multi_compile_instancing
            #pragma multi_compile _ _MAIN_LIGHT_SHADOWS _MAIN_LIGHT_SHADOWS_CASCADE
            #pragma multi_compile_fragment _ _ADDITIONAL_LIGHTS
            #pragma multi_compile _ _CLUSTER_LIGHT_LOOP
            #pragma multi_compile_fragment _ _SHADOWS_SOFT _SHADOWS_SOFT_LOW _SHADOWS_SOFT_MEDIUM _SHADOWS_SOFT_HIGH
            #include_with_pragmas "Packages/com.unity.render-pipelines.universal/ShaderLibrary/Fog.hlsl"
            #include "SylvaImpostor.hlsl"
            ENDHLSL
        }

        Pass
        {
            Name "ShadowCaster"
            Tags { "LightMode" = "ShadowCaster" }
            ColorMask 0
            Cull Off

            HLSLPROGRAM
            #pragma target 4.5
            #pragma vertex VertShadow
            #pragma fragment FragShadow
            #pragma multi_compile_instancing
            #pragma multi_compile_vertex _ _CASTING_PUNCTUAL_LIGHT_SHADOW
            #include "SylvaImpostor.hlsl"
            ENDHLSL
        }

        Pass
        {
            Name "DepthOnly"
            Tags { "LightMode" = "DepthOnly" }
            ColorMask R
            Cull Off

            HLSLPROGRAM
            #pragma target 4.5
            #pragma vertex Vert
            #pragma fragment FragDepth
            #pragma multi_compile_instancing
            #include "SylvaImpostor.hlsl"
            ENDHLSL
        }

        Pass
        {
            Name "DepthNormals"
            Tags { "LightMode" = "DepthNormalsOnly" }
            Cull Off

            HLSLPROGRAM
            #pragma target 4.5
            #pragma vertex Vert
            #pragma fragment FragNormals
            #pragma multi_compile_instancing
            #include "SylvaImpostor.hlsl"
            ENDHLSL
        }
    }
}
