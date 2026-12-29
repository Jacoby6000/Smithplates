# Regenerate without losing application changes

Build a candidate next to the last working output. A second run into an
existing tree can leave old files behind. For example, after an operation
moves to another route group, a stale module can still satisfy an import.

## Decide what you can replace

| Files | Owner | When you regenerate |
| --- | --- | --- |
| Generated models, routes, clients, repository implementations | Generator | Replace each complete, dedicated output tree. |
| Adapters, application startup, credentials, custom queries | Application | Update callers when the generated signatures change. |
| Generated tests and SQL `tests/conftest.py` | Generator | Compare fixtures before copying. Keep hand-written tests and shared fixtures separate. |
| Migrations already applied to a database | Migration history | Keep their names and contents. Review a [new forward migration](sql/migrations.md) separately. |

## Compare two builds

Start in the [HTTP tutorial](../tutorials/http.md) project with its virtual
environment active and the working version of your model. Use fresh `before/`
and `after/` directories. Keep the same CLI, traits and settings while you
change the model.

```sh
smithy build --projection source --plugin smithplates --output before
```

Change the operation URI from `/health` to `/ready` in `model/api.smithy`.
Build again and compare:

```sh
smithy build --projection source --plugin smithplates --output after
diff -ru before/source/smithplates after/source/smithplates
```

`diff` returns 1 for differences. Look for the new path in the server
and client. Investigate unexpected removals or changes to shared types.
If a build fails, stop and [check the failure](troubleshooting.md) before
comparing files.

## Test the candidate

Change `client.get("/health")` to `client.get("/ready")` in `check_http.py`.
Update the printed route too. Point Python at the new
output only:

```sh
PYTHONPATH=after/source/smithplates/src python check_http.py
```

The response should still be HTTP 200 with `{"status": "ok"}`. A 404
often means a caller or an imported module still uses the old path.

## Adopt or roll back

If your build imports generated code directly, switch its source path to the
tested directory. If you check in generated code, replace only the directories
you identified above. Review additions **and deletions** in version control.
Commit the model, settings, generated files and caller updates together.

To roll back this example, restore the old model and caller and use
`before/source/smithplates/src` again. Restoring code cannot undo a database
change. Test schema upgrades and recovery on a copy before deployment.
