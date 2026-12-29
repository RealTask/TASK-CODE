---
name: frontend-design
description: Build accessible, responsive, polished user interfaces.
---

# Frontend Design

Use when creating or restyling web UI.

## Guidelines

- Start from the user's task and the information hierarchy, not from decoration.
- Use a consistent spacing scale (4/8 px), a type scale, and one accent colour with clear contrast.
- Semantic HTML first: buttons are `<button>`, landmarks are `<header>`, `<main>`, `<nav>`.
- Keyboard: every interactive element is focusable, has a visible focus ring, and works without a mouse.
- Contrast: body text at least 4.5:1; never encode meaning by colour alone.
- States: hover, focus, active, disabled, loading, empty and error states for every component.
- Responsive: mobile-first, fluid grids, no horizontal scroll at 320 px.
- Motion: short (150-250 ms) transitions, respect `prefers-reduced-motion`.
- No placeholder copy in delivered UI; use realistic content.
