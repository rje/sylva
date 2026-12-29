using System;
using UnityEngine;

namespace Sylva
{
    /// <summary>All meshes of a plant, and where the parts of the full plant are. One binary file, because Unity would else write it as text.</summary>
    [PreferBinarySerialization]
    public sealed class SylvaParts : ScriptableObject
    {
        /// <summary>A twig, leaf or cap that occurs many times.</summary>
        [Serializable]
        public sealed class Part
        {
            public Mesh mesh;
            public Material[] materials;
            public Matrix4x4[] places;
            /// <summary>Open sky around each place: xyz more of it in that direction, w on average, less 1. Empty where it was not measured.</summary>
            public Vector4[] sky;

            /// <summary>What the colour of each place is multiplied by, less 1. Empty in older files.</summary>
            public Vector4[] tint;

            /// <summary>What carries each place in the wind: its limb plus 1, the place on the limb, the twig's share at its foot, and what its far end adds. Empty if the plant stands still.</summary>
            public Vector4[] wind = Array.Empty<Vector4>();
        }

        public Part[] parts = Array.Empty<Part>();
        /// <summary>What the parts can cover, in the plant's own space.</summary>
        public Bounds bounds;
    }
}
