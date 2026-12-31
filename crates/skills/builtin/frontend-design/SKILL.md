---
name: frontend-design
description: Build accessible, responsive, polished user interfaces.
---

# Frontend Design

Use when creating or restyling web UI.

## Workflow

1. **Start from the user's task** and the information hierarchy: what must be seen first, what actions are primary, what can be progressive disclosure.
2. **Define tokens** before components: spacing scale (4/8 px), type scale, color roles (surface, text, accent, success, warning, danger), radii and shadows. Support light and dark themes via CSS variables.
3. **Structure semantically**: landmarks (`header`, `nav`, `main`, `aside`, `footer`), headings in order, buttons for actions, links for navigation, labeled form controls.
4. **Design all states**: default, hover, focus-visible, active, disabled, loading, empty, error and success. Never rely on colour alone to convey meaning.
5. **Make it accessible**: keyboard operable, visible focus rings, contrast at least 4.5:1 for body text and 3:1 for large text/UI, alt text for meaningful images, `prefers-reduced-motion` respected, touch targets at least 40 px.
6. **Make it responsive**: mobile-first, fluid grids, no horizontal scroll at 320 px, test intermediate widths.
7. **Polish details**: consistent alignment, optical spacing, realistic content (no lorem ipsum), sensible loading placeholders, smooth 150-250 ms transitions.
8. **Verify** by running the dev server/build and checking the rendered result at narrow and wide viewports.

## Rules

- Prefer semantic HTML and native controls over ARIA-heavy custom widgets; when custom widgets are required, implement expected keyboard behaviour.
- Do not add a UI framework or icon library unless the project already uses it or the user asks.
- Avoid layout shift and avoid hiding content behind hover-only interactions.
- Keep CSS specificity low; use utility classes or scoped styles consistent with the project.

## Output

Describe the layout decisions, accessibility considerations and how the result was verified.
