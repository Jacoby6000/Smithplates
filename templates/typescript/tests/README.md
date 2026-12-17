# TypeScript template golden tests

Golden cases live under `templates/typescript/tests/<case-name>/`. Each case runs `smithy build` via the same [`SmithyBuildTemplateRunner`](../../../modules/smithplates-plugin/src/test/scala/com/jacoby6000/smithplates/plugin/codegentest/SmithyBuildTemplateRunner.scala) / [`CodegenTemplateTestSuite`](../../../modules/smithplates-plugin/src/test/scala/com/jacoby6000/smithplates/plugin/codegentest/CodegenTemplateTestSuite.scala) path as Python goldens. Fixture `smithy-build.json` files omit `maven.dependencies`; the runner loads the plugin from the sbt test classpath.

Fixtures with a `tsconfig.json` are type-checked by the TypeScript language harness; root `*.test.ts` files are also executed with `tsx` during normal template validation.

Bundled TypeScript templates are **HTTP client + models only** (axios or fetch). There is no TypeScript SQL or HTTP server golden suite today.

## Layout

```
templates/typescript/tests/<case-name>/
  smithy/smithy-files.smithy
  smithy-build.json                # smithplates.typescript.http.client; no maven block
  expected/
    src/generated/<smithy namespace>/client/*.ts
    src/generated/<smithy namespace>/clients/*.ts
    src/generated/<smithy namespace>/*.ts
    src/generated/smithplates/codegen/http/httpProblem.ts   # shared HttpProblem base when @httpProblem is used
```

## Cases

| Case | What it validates |
|------|-------------------|
| `http-fetch-combined-api` | Fetch client + models for a multi-route `@httpService` |
| `http-axios-combined-api` | Axios client variant of the same shape |
| `http-fetch-long-api`, `http-axios-long-api` | Modeled `Long` guards on generated REST clients against a loopback server |
| `http-fetch-websocket-api` | `@websocket` client (`websocketClient.ts`) with fetch REST clients |

## Run golden render comparison

```bash
./scripts/run-template-golden-tests.sh
```

By default this runs the full `CodegenTemplateTestSuite` (Python **and** TypeScript
cases). The script's `--target` flag is Python harness-oriented for scoped runs;
for TypeScript-only golden iteration prefer:

```bash
sbtn "smithplatesPlugin/testOnly *CodegenTemplateTestSuite*"
```

TypeScript goldens are part of the shared suite (not `./validate --target typescript`). Example typecheck for generated consumer code: `./validate --target examples/typescript`.

## Refresh goldens

```bash
sbtn 'generateGoldenTemplatesFor typescript <case-name> [<case-name> ...]'
```

## Execution / typecheck

Run `./language-test-harnesses/typescript/run-linters.sh` and
`./language-test-harnesses/typescript/run-tests.sh` from the repository root.
These scripts type-check and execute fixtures with `tsconfig.json`.
