"""Thin Python `usdview` PluginContainer integrating Sylva's pure-Rust `sylva_py`
generator and hot-reload sync signal directly inside Pixar's `usdview`.

Install runtime requirements (when running inside a USD-enabled environment):
    maturin develop --manifest-path crates/sylva-py/Cargo.toml --release
    export PXR_PLUGINPATH_NAME=<path-to-repo>/python/sylva_usdview
    export SYLVA_OUT_DIR=<optional-output-directory>
"""

import os
import re
from pathlib import Path
from typing import Optional

try:
    from pxr import Tf
    from pxr.Usdviewq.plugin import PluginContainer
except ImportError:  # Allow syntax checks & standalone testing without Pixar's C++ SDK
    Tf = None  # type: ignore[assignment]
    class PluginContainer:  # type: ignore[no-redef]
        pass


class SylvaUsdviewPlugin(PluginContainer):
    """Adds a 'Sylva' menu to `usdview` to regenerate & hot-reload foliage layers."""

    def __init__(self, *args, **kwargs):
        self._last_stamp: Optional[str] = None
        self._last_root: Optional[str] = None
        super().__init__(*args, **kwargs)

    def _resolve_out_root(self, usdviewApi) -> Path:
        env_root = os.environ.get("SYLVA_OUT_DIR")
        if env_root:
            return Path(env_root)
        stage = getattr(usdviewApi, "stage", None)
        if stage is not None:
            # First inspect selected/default prim's defining prim stack (works inside master shot stages!)
            sel_prims = getattr(usdviewApi, "selectedPrims", None) or []
            prim = sel_prims[0] if sel_prims else stage.GetDefaultPrim()
            if prim is not None and prim.IsValid():
                for spec in getattr(prim, "GetPrimStack", lambda: [])() or []:
                    layer = getattr(spec, "layer", None)
                    real_path = getattr(layer, "realPath", "") if layer is not None else ""
                    if real_path:
                        cur = Path(real_path).resolve().parent
                        for _ in range(4):
                            if (cur / ".usdview_reload").exists():
                                return cur
                            if (cur / "layers").is_dir() and cur.parent.exists():
                                return cur.parent
                            if cur == cur.parent:
                                break
                            cur = cur.parent
            root_layer = stage.GetRootLayer()
            real_path = getattr(root_layer, "realPath", "")
            if real_path:
                cur = Path(real_path).resolve().parent
                for _ in range(4):
                    if (cur / ".usdview_reload").exists() or (cur.parent / ".usdview_reload").exists():
                        return cur if (cur / ".usdview_reload").exists() else cur.parent
                    if (cur / "layers").is_dir() and cur.parent.exists():
                        return cur.parent
                    if cur == cur.parent:
                        break
                    cur = cur.parent
        return Path.cwd() / "out"

    def registerPlugins(self, plugRegistry, usdviewApi):
        self._api = usdviewApi
        self._last_stamp: Optional[str] = None
        self._action = plugRegistry.registerCommandPlugin(
            "SylvaUsdviewPlugin.regenerate",
            "Regenerate Selected Sylva Asset",
            self.regenerate_selected,
        )
        self._reload_action = plugRegistry.registerCommandPlugin(
            "SylvaUsdviewPlugin.reload",
            "Sync Reload from sylva-studio",
            self.sync_reload,
        )

    def configureView(self, plugRegistry, plugUIBuilder):
        menu = plugUIBuilder.findOrCreateMenu("Sylva")
        menu.addItem(self._action)
        menu.addItem(self._reload_action)

    def regenerate_selected(self, usdviewApi):
        try:
            import sylva_py  # Built via maturin from crates/sylva-py
        except ImportError as exc:
            usdviewApi.PrintStatus(f"Sylva error: sylva_py not installed ({exc})")
            return

        stage = getattr(usdviewApi, "stage", None)
        if stage is None:
            usdviewApi.PrintStatus("Sylva: no active USD stage.")
            return
        sel_prims = getattr(usdviewApi, "selectedPrims", None) or []
        prim = sel_prims[0] if sel_prims else stage.GetDefaultPrim()
        if prim is None or not prim.IsValid():
            usdviewApi.PrintStatus("Sylva: no valid prim selected or default prim set.")
            return
        sp_attr = prim.GetAttribute("sylva:species")
        seed_attr = prim.GetAttribute("sylva:seed")
        if not sp_attr or not sp_attr.HasValue():
            usdviewApi.PrintStatus("Sylva: selected prim is missing required 'sylva:species' attribute.")
            return
        species = sp_attr.Get()
        is_toml_path = isinstance(species, str) and species.endswith(".toml")
        if is_toml_path:
            sp_path = Path(species)
            if ".." in sp_path.parts:
                usdviewApi.PrintStatus(f"Sylva error: unsafe recipe path '{species}'")
                return
            resolved_sp: Optional[Path] = None
            if not sp_path.is_absolute():
                for spec in getattr(prim, "GetPrimStack", lambda: [])() or []:
                    layer = getattr(spec, "layer", None)
                    real_p = getattr(layer, "realPath", "") if layer is not None else ""
                    if real_p:
                        cand_p = (Path(real_p).resolve().parent / sp_path).resolve()
                        if cand_p.is_file():
                            resolved_sp = cand_p
                            break
            if resolved_sp is None and sp_path.is_file():
                resolved_sp = sp_path.resolve()
            if resolved_sp is None:
                usdviewApi.PrintStatus(f"Sylva error: missing recipe path '{species}'")
                return
            species = str(resolved_sp)
        elif not isinstance(species, str) or not re.fullmatch(r"[a-z0-9_]+", species):
            usdviewApi.PrintStatus(f"Sylva error: unsafe or invalid species id '{species}'")
            return
        seed = None
        if seed_attr and seed_attr.HasValue():
            try:
                seed = int(seed_attr.Get())
            except (TypeError, ValueError) as exc:
                usdviewApi.PrintStatus(f"Sylva error: invalid sylva:seed value ({exc})")
                return
            if seed < 0:
                usdviewApi.PrintStatus("Sylva error: sylva:seed must be non-negative.")
                return
        out_root = self._resolve_out_root(usdviewApi)
        # Resolve asset directory from the prim's defining asset layer (NEVER clobber a master shot/layout stage!)
        out_dir: Optional[Path] = None
        prim_stack = getattr(prim, "GetPrimStack", lambda: [])() or []
        for spec in prim_stack:
            layer = getattr(spec, "layer", None)
            if layer is None or getattr(layer, "anonymous", False):
                continue
            lp = getattr(layer, "realPath", "")
            if lp:
                cand = Path(lp).resolve().parent
                if (cand / "layers").is_dir() and (cand / "recipe.toml").is_file():
                    out_dir = cand
                    break
        if out_dir is None:
            root_layer = stage.GetRootLayer()
            real_path = getattr(root_layer, "realPath", "")
            if real_path:
                cand = Path(real_path).resolve().parent
                if (cand / "layers").is_dir():
                    out_dir = cand
        if out_dir is None:
            out_stem = Path(species).stem if is_toml_path else species
            out_dir = out_root / out_stem
        # Prefer full saved `recipe.toml` (preserves sculpted [[edits]], growth curves, and foliage tweaks!)
        rec_attr = prim.GetAttribute("sylva:recipePath")
        recipe_target = species
        if rec_attr and rec_attr.HasValue():
            rel = str(rec_attr.Get())
            if rel and ".." not in Path(rel).parts:
                cand_rec = (out_dir / rel).resolve()
                if cand_rec.is_file():
                    recipe_target = str(cand_rec)
        elif (out_dir / "recipe.toml").is_file():
            recipe_target = str((out_dir / "recipe.toml").resolve())
        elif (out_dir / "layers" / "recipe.toml").is_file():
            recipe_target = str((out_dir / "layers" / "recipe.toml").resolve())
        season_attr = prim.GetAttribute("sylva:season")
        age_attr = prim.GetAttribute("sylva:age")
        target_attr = prim.GetAttribute("sylva:target")
        tex_attr = prim.GetAttribute("sylva:textureResolution")
        density_attr = prim.GetAttribute("sylva:density")
        style_attr = prim.GetAttribute("sylva:style")
        season = str(season_attr.Get()) if (season_attr and season_attr.HasValue()) else None
        try:
            age = float(age_attr.Get()) if (age_attr and age_attr.HasValue()) else None
            target = str(target_attr.Get()) if (target_attr and target_attr.HasValue()) else None
            tex_res = int(tex_attr.Get()) if (tex_attr and tex_attr.HasValue()) else 4096
            density = float(density_attr.Get()) if (density_attr and density_attr.HasValue()) else None
            style = str(style_attr.Get()) if (style_attr and style_attr.HasValue()) else None
        except (TypeError, ValueError) as exc:
            usdviewApi.PrintStatus(f"Sylva error: invalid regeneration attribute ({exc})")
            return
        try:
            kwargs = {"seed": seed, "tex_res": tex_res}
            if target:
                kwargs["target"] = target
            if season:
                kwargs["season"] = season
            if age is not None:
                kwargs["age"] = age
            if density is not None:
                kwargs["density"] = density
            if style:
                kwargs["style"] = style
            root_usda = sylva_py.generate(recipe_target, str(out_dir), **kwargs)
            stage.Reload()
            signal = out_root / ".usdview_reload"
            if signal.exists():
                self._last_root = str(out_root)
                self._last_stamp = signal.read_text(encoding="utf-8").strip()
            else:
                self._last_root = str(out_root)
                self._last_stamp = None
            usdviewApi.PrintStatus(f"Sylva regenerated {root_usda}")
        except Exception as exc:
            usdviewApi.PrintStatus(f"Sylva regeneration failed: {exc}")

    def sync_reload(self, usdviewApi):
        stage = getattr(usdviewApi, "stage", None)
        if stage is None:
            usdviewApi.PrintStatus("Sylva: no active USD stage.")
            return
        out_root = self._resolve_out_root(usdviewApi)
        if str(out_root) != self._last_root:
            self._last_root = str(out_root)
            self._last_stamp = None
        signal = out_root / ".usdview_reload"
        if not signal.exists():
            usdviewApi.PrintStatus(f"Sylva: no reload signal found at {signal}")
            return
        try:
            stamp = signal.read_text(encoding="utf-8").strip()
            if stamp == self._last_stamp:
                usdviewApi.PrintStatus(f"Sylva: already at revision {stamp}")
                return
            self._last_stamp = stamp
            stage.Reload()
            usdviewApi.PrintStatus(f"Sylva hot-reloaded revision {stamp}")
        except Exception as exc:
            usdviewApi.PrintStatus(f"Sylva hot-reload failed: {exc}")


if Tf is not None:
    Tf.Type.Define(SylvaUsdviewPlugin)
