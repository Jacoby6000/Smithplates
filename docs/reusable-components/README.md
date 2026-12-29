# Reuse the architecture diagram

Edit [architecture-pipeline.mmd](architecture-pipeline.mmd), not the fenced
copy in [Architecture](../contributing/architecture.md#codegen-pipeline).
Keep labels short and check the rendered page at normal reading width.

To add the figure to another Markdown page, insert this **fragment** once,
outside a code fence:

```html
<!-- architecture-pipeline.mmd:start -->
<!-- architecture-pipeline.mmd:end -->
```

From the repository root, regenerate and verify the copies:

```bash
python3 scripts/sync_reusable_components.py
python3 scripts/sync_reusable_components.py --check
git diff -- docs
```

The [sync script](../../scripts/sync_reusable_components.py) wraps `.mmd`
files in `mermaid` fences and replaces the first marked block per page.
It ignores this directory when finding pages. Every file here except
`README.md` must have a supported extension.

If `--check` succeeds but no diagram appears, check the filename and start
marker. A missing start marker makes the page invisible to the script.
The check compares text; it does not render Mermaid.
