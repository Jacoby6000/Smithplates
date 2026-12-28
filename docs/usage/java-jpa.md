# Java SQL entities

The [Rust generator](rust-run.md) produces one Java class per `@sqlTable`
in the projection. No `@sqlService` is required. Save this as `settings.json`:

```json
{
  "java": {
    "sql": {
      "postgres": { "enable": true, "migrationLocation": "db" },
      "outputs": [{
        "sourceOutputDir": "src/main/java",
        "testOutputDir": "src/test/java"
      }]
    }
  }
}
```

Run `smithplates --settings settings.json --output out < model.json`.
For the [example model](../../templates/java/tests/sql-entities/smithy/),
add `out/src/main/java` to your Java source roots and apply
`out/db/v1_initial_schema.sql` to an empty PostgreSQL database.
Omit `postgres` to generate entities alone. See [SQL settings](configuration.md#sql-settings)
for SQLite and shared migration paths.

The default package is `generated.<table namespace>`. Set `sql.rootNamespace`
to change the prefix or `sql.packageName` to replace the whole package.
An output entry's `packageName` takes precedence. Omit `services` for
table-only models. A service filter must match to enable the entry; an
enabled entry always includes the full schema.

The bundled `java.sql.entity` uses a table context. Service templates in
`additionalTemplatesDirectory` cannot override it. A complete filesystem
replacement via `templateDirectory` uses the custom Java deck's
`base_config.json` and requires a service as before.

## Use the entities

Use Java 17+, `jakarta.persistence:jakarta.persistence-api:3.2.0`, a
Persistence 3.2 provider and a JDBC driver. Register the entity packages
with your persistence unit. For example, inside a transaction with an
`EntityManager em`:

```java
var account = new generated.example.accounts.Account();
account.setLabel("West");
account.setStatus(generated.example.accounts.Account.StatusValue.NEW);
account.setMetadata("{\"active\":true}");
em.persist(account);
```

The example works with Hibernate ORM 7.2.0.Final and pgJDBC 42.7.8 on
PostgreSQL 16. Set `stringtype=unspecified` on the JDBC connection
(for example `jdbc:postgresql://localhost/app?stringtype=unspecified`)
so PostgreSQL infers `jsonb` and native enum parameter types. This affects
all string parameters on the connection. `columnDefinition` describes
storage; it does not change JDBC binding. Verify provider and driver
bindings for your database, especially SQLite UUID, timestamp and boolean
storage. Use the generated migrations for schema creation.

Smithplates generates no Java repositories, service stubs, tests, data
source, `persistence.xml` or `SessionFactory` configuration. The common
SQL output settings still require `testOutputDir`.

## Mappings and limits

- Entities use field access, a public no-argument constructor and accessors.
  Column names, nullability, `@sqlVarchar` lengths and named or unique
  indexes follow the [SQL traits](sql-plugin.md). Simple Java entity names
  must be unique across packages. JPQL queries use the class name with
  `_` appended for reserved words, for example `SELECT o FROM Order_ o`
  for class `Order`. Keep package names lowercase to avoid
  clashes with entity types. Smithplates checks for class/package conflicts
  across entries sharing a source directory.
- Primary keys use `@Id`. Composite keys use a nested `<Entity>Id` record
  and `@IdClass`. Assign all composite key fields before persisting.
  Generated IDs require one key: `IDENTITY` for `@sqlAutoIncrement`,
  `UUID` for `@sqlAutoUuid`. Blob, JSON and `Instant` keys are unsupported.
  `epoch-seconds` can be a simple key only: Java record equality distinguishes
  decimal scales that SQL treats as equal.
- Foreign keys become lazy owning-side `@ManyToOne` fields, or `@OneToOne`
  with `@sqlUniqueIndex`. Set the referenced entity on the field. For a
  foreign key that is also a primary key, set the scalar ID instead; a
  read-only `<field>Reference` exposes the association on load. The target
  must be a single primary or unique column. References to one component
  of a composite primary key are unsupported, even with a unique index.
  PostgreSQL joins require matching storage types. Use the exact column
  spelling for type inheritance. UUIDs propagate through chained foreign
  keys. For other types, declare matching SQL types on intermediate keys.
  No inverse collections or cascades are generated.
- UUIDs use `java.util.UUID`. `@PrePersist` fills non-ID auto UUIDs and
  managed timestamps. Creation timestamps and non-ID auto UUIDs are
  insert-only. `@PreUpdate` refreshes `@sqlUpdatedTimestamp`. These
  callbacks use the application clock. Timestamps use `Instant`, or
  `BigDecimal` seconds for `epoch-seconds`.
- `Document` and `@sqlJson` use serialized JSON strings. Supply valid JSON;
  Java `null` represents SQL NULL. Enabling PostgreSQL selects `jsonb`
  and native enum definitions, otherwise JSON uses `text`.
- Nested Java enums use `@EnumeratedValue` for Smithy strings and an
  `AttributeConverter` for 32-bit integers. For enum primary keys, set
  the stored `String` or `Integer` value directly. Record ID
  classes and `@EnumeratedValue` require Persistence 3.2 support.
