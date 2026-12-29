# Generate Java persistence entities

Use `java.sql` in the [Rust preview](rust-run.md) to turn each `@sqlTable`
into a Jakarta Persistence 3.2 entity. You don't need an `@sqlService` or
a database connection to generate classes. The released Scala plugin
(v0.12.1) doesn't include this target.

## Generate classes with or without DDL

Start with a projected Smithy 2.0 `model.json`. For a small example, assemble
the [account and profile models](../../templates/java/tests/sql-entities/smithy/)
with the matching [trait definitions](../../rust/traits/models/). Save this
as `settings.json`:

```json
{
  "java": {
    "sql": {
      "postgres": {"enable": true, "migrationLocation": "db"},
      "outputs": [{
        "sourceOutputDir": "src/main/java",
        "testOutputDir": "src/test/java"
      }]
    }
  }
}
```

```sh
smithplates --settings settings.json --output out < model.json
```

Add `out/src/main/java` to your source roots. For the example, look for
`generated/example/accounts/Account.java`, `generated/example/profiles/Profile.java`
and `generated/example/profiles/Membership.java`. Review `out/db/v1_initial_schema.sql`
before applying it to an **empty** PostgreSQL database.

- For classes alone, omit `postgres`. For a SQLite snapshot, use `sqlite`
  instead. If you also generate Python SQL for the same dialect, match
  its [migration location](configuration.md#sql-settings).
- Without `services`, you get every projected table. If you supply a filter,
  a service must match to activate the entry; that entry still generates
  **all** tables. Filter the projection to change the table set.
- The default package is `generated.<table namespace>`. Change the prefix
  with `java.sql.rootNamespace` or replace the entire package with
  `java.sql.packageName`. An output entry's `packageName` wins. Java paths
  follow the resulting package.
- Keep `testOutputDir`; the shared SQL settings require it even though the
  Java target generates no tests. You supply repositories, service code,
  data source, persistence unit and provider configuration.

## Use the entities

Use Java 17+, `jakarta.persistence:jakarta.persistence-api:3.2.0`, a
Persistence 3.2 provider and your JDBC driver. Register the entity packages
with your persistence unit. Use the generated DDL rather than asking the
provider to infer the schema.

**Check parameter binding first.** The [Account mapping](../../templates/java/tests/sql-entities/expected/src/generated/example/accounts/Account.java)
uses strings for JSON and the stored enum value. `columnDefinition` describes
storage but doesn't select a JDBC binder. With Hibernate ORM 7.2.0.Final,
pgJDBC 42.7.8 and PostgreSQL 16, use a connection URL such as
`jdbc:postgresql://localhost/app?stringtype=unspecified` so PostgreSQL infers
`jsonb` and native enum types. This changes binding for **all** string
parameters on that connection. Test other provider/driver combinations,
especially SQLite UUIDs, timestamps and booleans.

Java fragment for a test transaction with a dedicated `EntityManager em`
and `generated.example.accounts.Account` imported:

```java
var account = new Account();
account.setLabel("West");
account.setStatus(Account.StatusValue.NEW);
account.setMetadata("{\"active\":true}");
em.persist(account);
em.flush();
var id = account.getId();
em.clear();
var saved = em.find(Account.class, id);
if (saved == null || saved.getStatus() != Account.StatusValue.NEW) {
    throw new IllegalStateException("Account did not round-trip");
}
```

Clearing the persistence context forces a new lookup instead of returning
the managed instance. Verify the stored `status` is `new-account`, not
`NEW`, and that `metadata` contains a JSON object. Roll back the test.

## Mappings and limits

### Decide which fields to set

| Model | What to do |
| --- | --- |
| Simple `@sqlPrimaryKey` | Set the `@Id` yourself unless it uses `@sqlAutoIncrement` (`IDENTITY`) or `@sqlAutoUuid` (`UUID`). Generated IDs require a single key. |
| Composite key | Assign every key field before `persist`. Use the nested `<Entity>Id` record with `find`; the class uses `@IdClass`. Blob, JSON and `Instant` keys aren't supported. Use `epoch-seconds` only for a simple key: record equality distinguishes decimal scales that SQL treats as equal. |
| Foreign key | Set the referenced entity. `Account.sponsor` is a lazy owning `@ManyToOne`; `Profile.owner` has `@sqlUniqueIndex`, so it's `@OneToOne`. Persist the parent yourself. You get no cascades or inverse collections. |
| Foreign key in a primary key | Set the scalar ID, for example `Membership.account`. Read `accountReference` after loading. The association is read-only. Don't put generation traits on foreign keys. |
| Managed columns | `@PrePersist` sets non-ID auto UUIDs and managed timestamps from application code. Creation timestamps and non-ID auto UUIDs are insert-only. `@PreUpdate` refreshes `@sqlUpdatedTimestamp`. Use one generation trait per column. |

Reference a single primary or unique column, never one component of a
composite primary key, even if separately unique. Match the exact physical
column spelling. UUID storage follows chained references. For other types,
match storage at every link; PostgreSQL joins require compatible columns.

### Check conversions and names

- UUIDs use `java.util.UUID`; timestamps use `Instant` or `BigDecimal`
  for `epoch-seconds`. Lifecycle timestamps use the application clock.
- Supply valid serialized JSON strings for `Document` and `@sqlJson`.
  Java `null` means SQL `NULL`. Enabling `postgres` selects `jsonb` and
  native string enum definitions; otherwise JSON uses `text`.
- Use nested enum constants for non-key columns. String enums use
  `@EnumeratedValue`; integer enums use a 32-bit `AttributeConverter`.
  For enum keys, assign the stored `String` or `Integer` directly.
- Entities use field access, public no-argument constructors and accessors.
  Check physical names, nullability, `@sqlVarchar` lengths and indexes
  against your [SQL model](sql-plugin.md#model-tables-and-keys).
- Keep packages lowercase and entity names unique across packages. The
  generator checks class/package collisions across entries sharing a source
  directory. Reserved JPQL names gain `_`: query class `Order` with the
  JPQL fragment `SELECT o FROM Order_ o`.

The bundled `java.sql.entity` template receives a table, not a service.
You can't override it with a service template in `additionalTemplatesDirectory`.
A complete replacement via `templateDirectory` needs a service and the
custom Java deck's `base_config.json`. See [Java planning](../contributing/sql-architecture.md#java-entities).
