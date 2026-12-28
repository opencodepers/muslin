# Muslin design and visual-quality standard

This is the contributor and agent contract for Muslin's native Rust/egui editor and browser application. It supplements the current Spectrum 2 implementation and the repository's workbench and audit documentation.

## Visual identity: Adobe Spectrum 2

**Adobe Spectrum 2 is the required visual language for the current Muslin editor and web app.** The current token generator, generated token files, primitive layer and `AGENTS.md` audit gate are authoritative. Older Primer wording in legacy brand/history material must not be used to reintroduce Primer styling.

- Use the pinned Adobe Spectrum token source in `design/spectrum-tokens` and the generator `design/gen-spectrum2.mjs`. Never hand-edit `web/vendor/spectrum2.css` or `crates/muslin-app/src/spectrum_tokens.rs`.
- Use `web/src/primitives.js` and `crates/muslin-app/src/primitives.rs`; preserve matching primitive names and shapes across web and desktop.
- Do not use raw egui widgets or ad-hoc CSS when a Spectrum 2 primitive exists. Do not hard-code colours, font sizes, spacing, radii or control geometry.
- Preserve the existing S2 typography stack, including Adobe Clean when installed and the bundled Source Sans 3 / Inter fallbacks. Do not introduce an unrelated font.
- Keep dark and light themes, comfortable and compact densities, existing component anatomy, keyboard behavior and reduced-motion support consistent across both surfaces.
- Do not add gradients, glows, glass effects or decorative treatments outside the established Spectrum 2 language.

## Precision is part of correctness

- Use generated Spectrum tokens for every spacing value, inset, gap, control height, border, radius and type role.
- Equivalent controls must have equivalent dimensions, padding and spacing. Repeated fields, tabs, toolbar buttons, inspector sections and panel headers must align exactly.
- Centre icons optically inside their hit areas. Inspect the gap from the icon to all four container edges; no icon may touch one border while floating away from the others.
- Keep icon-to-label gaps consistent and align the pair as one visual unit.
- Check text baselines, glyph optical centres, numeric alignment and border-to-content distance.
- Avoid 1–2 px drift, clipped glyphs, uneven corners, doubled borders, inconsistent stroke weights and accidental layout shifts between states.

## Components and states

Use the established Spectrum 2 primitives for buttons, ActionButtons, sliders, number/text fields, pickers, tabs, segmented controls, switches, checkboxes, sections/disclosures, badges, links, cards, tooltips, dialogs, scrollbars and layout structures.

Every changed component must be represented in the workbench and checked in applicable default, hover, active, focus, disabled, loading, error and empty states; dark/light themes; comfortable/compact densities; desktop and mobile layouts. Preserve keyboard navigation, focus visibility, accessible labels and usable hit targets.

## Mandatory visual QA

1. Run the real desktop app and browser app. Do not rely on code review, a static mock-up or a build-only check.
2. Add or update the desktop `spectrum-workbench` and web `workbench.html` specimens for changed components and states.
3. Capture fresh screenshots in `docs/measurements/` for dark and light, comfortable and compact where relevant, and responsive web widths including the existing phone target.
4. Compare with the current Spectrum 2 baseline and inspect at 1:1, then at 300–400% zoom.
5. Inspect all four icon insets, icon-to-label spacing, field padding, border-to-content distance, typography baselines, focus-ring offset, clipping and 1–2 px misalignment.
6. Compare repeated components side by side in the workbench and in their real editor context. Inspect desktop and browser independently.
7. Fix every visible defect and retake the screenshots. Record the defect, cause, fix and before/after evidence in `docs/DESIGN_AUDIT.md`.
8. Run `node web/scripts/check-spectrum.mjs` and all relevant desktop, browser and screenshot checks. A passing token check does not prove visual polish.

The design-system gate in `AGENTS.md` remains mandatory: no feature work before the component workbench exists and the visual audit is clean. Do not mark the gate complete or claim it is clean based only on adding this guide.

## Definition of done

The change uses generated Spectrum 2 tokens and shared primitives only; has no visible spacing, icon, border or typography defects; covers the required states, themes, densities and viewports; has fresh inspected screenshots and audit evidence; and passes the relevant token, formatting, test, desktop and web checks. State any unverified browser/runtime path honestly.
