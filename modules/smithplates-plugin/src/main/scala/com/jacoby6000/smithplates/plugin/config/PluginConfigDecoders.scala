package com.jacoby6000.smithplates.plugin.config

import cats.syntax.all.*
import com.jacoby6000.smithplates.codegen.core.json.StrictJsonDecoding.makeStrict
import com.jacoby6000.smithplates.codegen.core.planning.OpenTelemetrySettings
import com.jacoby6000.smithplates.http.service.renderer.RequestValidationSettings
import com.jacoby6000.smithplates.plugin.HttpClientMode
import com.jacoby6000.smithplates.plugin.HttpClientTarget
import com.jacoby6000.smithplates.plugin.HttpLanguageTarget
import com.jacoby6000.smithplates.plugin.HttpOutputTarget
import com.jacoby6000.smithplates.plugin.HttpServerTarget
import com.jacoby6000.smithplates.plugin.HttpServiceOutputEntry
import com.jacoby6000.smithplates.plugin.LanguageTarget
import com.jacoby6000.smithplates.plugin.SmithplatesSqlSettings
import com.jacoby6000.smithplates.plugin.SqlDialectSettings
import com.jacoby6000.smithplates.plugin.SqlServiceOutputEntry
import com.jacoby6000.smithplates.sql.SqlValidated
import com.jacoby6000.smithplates.sql.model.InvalidPluginConfig
import io.circe.Decoder
import io.circe.DecodingFailure
import io.circe.Json
import io.circe.generic.semiauto.deriveDecoder

/** Circe decoders for smithplates plugin configuration JSON. */
object PluginConfigDecoders {
  given Decoder[HttpClientMode] = Decoder.decodeString.emap(HttpClientMode.parse)

  given Decoder[HttpOutputTarget] = Decoder.decodeString.emap {
    case "client"  => Right(HttpOutputTarget.Client)
    case "server"  => Right(HttpOutputTarget.Server)
    case "models"  => Right(HttpOutputTarget.Models)
    case "runtime" => Right(HttpOutputTarget.Runtime)
    case other     => Left(s"unknown HTTP output target '$other' (expected client, server, models or runtime)")
  }

  given Decoder[internal.SqlDialectJson] =
    deriveDecoder[internal.SqlDialectJson].makeStrict

  given Decoder[internal.SqlServiceOutputEntryJson] =
    deriveDecoder[internal.SqlServiceOutputEntryJson].makeStrict

  given Decoder[internal.ValidationJson] =
    deriveDecoder[internal.ValidationJson].makeStrict

  given Decoder[internal.HttpServerTargetJson] =
    deriveDecoder[internal.HttpServerTargetJson].makeStrict

  given Decoder[internal.HttpClientTargetJson] =
    deriveDecoder[internal.HttpClientTargetJson].makeStrict

  given Decoder[internal.HttpServiceOutputEntryJson] =
    internal.exactFields(deriveDecoder[internal.HttpServiceOutputEntryJson].makeStrict, "targets", "namespaces", "tags")

  given Decoder[internal.HttpLanguageTargetJson] =
    internal.exactFields(deriveDecoder[internal.HttpLanguageTargetJson].makeStrict, "namespacePackages")

  given Decoder[internal.LanguageTargetJson] =
    deriveDecoder[internal.LanguageTargetJson].makeStrict

  /** Internal implementation surface — not part of the stable API; subject to change without notice. */
  object internal {
    // Legacy keys retain makeStrict's case handling. Only omitted fields may default.
    def exactFields[A](decoder: Decoder[A], names: String*): Decoder[A] =
      Decoder.instance { cursor =>
        val invalid = cursor.value.asObject.flatMap(_.toList.collectFirst {
          case (key, value) if names.exists(name => name.equalsIgnoreCase(key) && (name != key || value.isNull)) =>
            DecodingFailure(s"HTTP field '$key' must use exact case and be non-null", cursor.history)
        })
        invalid.toLeft(()).flatMap(_ => decoder(cursor))
      }

    /** Keep the enable switch separate until all target overrides have been applied. */
    final case class TelemetryDefaults(enabled: Boolean = false, traces: Boolean = true, metrics: Boolean = true) {
      def effective: OpenTelemetrySettings = OpenTelemetrySettings(enabled && traces, enabled && metrics)

      def resolve(languageId: String, path: String, parent: Json): SqlValidated[TelemetryDefaults] = {
        val prefix = s"smithplates.$languageId${path}.openTelemetry"
        parent.hcursor.downField("openTelemetry").focus match {
          case None                              => this.validNel
          case Some(_) if languageId != "python" =>
            InvalidPluginConfig(s"$prefix is supported only for python").invalidNel
          case Some(value)                       =>
            value.asObject match {
              case None         => InvalidPluginConfig(s"$prefix must be an object").invalidNel
              case Some(fields) =>
                fields.toList
                  .traverse { case (key, field) =>
                    if (!Set("enabled", "traces", "metrics").contains(key)) {
                      InvalidPluginConfig(s"$prefix.$key is unknown; expected enabled, traces or metrics").invalidNel
                    } else {
                      field.asBoolean.map(key -> _).toValidNel(InvalidPluginConfig(s"$prefix.$key must be a boolean"))
                    }
                  }
                  .map { entries =>
                    val flags = entries.toMap
                    TelemetryDefaults(
                      flags.getOrElse("enabled", enabled),
                      flags.getOrElse("traces", traces),
                      flags.getOrElse("metrics", metrics))
                  }
            }
        }
      }
    }

    final case class SqlDialectJson(
        enable: Option[Boolean] = None,
        migrationLocation: Option[String] = None
    ) {
      def toDomain(key: String): SqlValidated[SqlDialectSettings] = {
        val enabled = enable.getOrElse(false)
        migrationLocation match {
          case Some(location) if enabled =>
            SmithplatesSqlSettings.internal.validateMigrationDirectory(key, location).map { directory =>
              SqlDialectSettings(enabled = true, migrationLocation = Some(directory))
            }
          case Some(location)            =>
            SqlDialectSettings(enabled = false, migrationLocation = Some(location)).validNel
          case None if enabled           =>
            SqlValidated.invalid(
              InvalidPluginConfig(
                s"smithplates language sql.$key requires `migrationLocation` when `enable` is true"
              )
            )
          case None                      =>
            SqlDialectSettings(enabled = false, migrationLocation = None).validNel
        }
      }
    }

    final case class SqlServiceOutputEntryJson(
        services: Option[List[String]] = None,
        sourceOutputDir: Option[String] = None,
        testOutputDir: Option[String] = None,
        packageName: Option[String] = None
    ) {
      def toDomain: SqlValidated[SqlServiceOutputEntry] = {
        val servicesFiltered = services.map(_.filter(_.nonEmpty)).filter(_.nonEmpty)
        (sourceOutputDir, testOutputDir) match {
          case (Some(src), Some(test)) =>
            SqlServiceOutputEntry(
              services = servicesFiltered,
              sourceOutputDir = src,
              testOutputDir = test,
              packageName = packageName
            ).validNel
          case (None, _)               =>
            SqlValidated.invalid(
              InvalidPluginConfig("smithplates sql output entry requires `sourceOutputDir`")
            )
          case (_, None)               =>
            SqlValidated.invalid(
              InvalidPluginConfig("smithplates sql output entry requires `testOutputDir`")
            )
        }
      }
    }

    final case class LanguageTargetJson(
        sqlite: Option[SqlDialectJson] = None,
        postgres: Option[SqlDialectJson] = None,
        templateDirectory: Option[String] = None,
        additionalTemplatesDirectory: Option[String] = None,
        rootNamespace: Option[String] = None,
        packageName: Option[String] = None,
        outputs: List[SqlServiceOutputEntryJson] = Nil
    ) {
      def toDomain: SqlValidated[LanguageTarget] =
        if (outputs.isEmpty) {
          SqlValidated.invalid(
            InvalidPluginConfig("smithplates.sql requires at least one entry in `outputs`")
          )
        } else {
          (
            sqlite.traverse(_.toDomain("sqlite")),
            postgres.traverse(_.toDomain("postgres")),
            outputs.traverse(_.toDomain)
          ).mapN { (sqliteDialect, postgresDialect, outputEntries) =>
            LanguageTarget(
              dialects = List(
                sqliteDialect.map("sqlite" -> _),
                postgresDialect.map("postgres" -> _)
              ).flatten.toMap,
              templateDirectory = templateDirectory,
              additionalTemplatesDirectory = additionalTemplatesDirectory,
              rootNamespace = rootNamespace,
              packageName = packageName,
              outputs = outputEntries
            )
          }
        }
    }

    final case class ValidationJson(strict: Option[Boolean], extra_fields: Option[String])

    final case class HttpServerTargetJson(
        webFramework: Option[String] = None,
        validation: Option[ValidationJson] = None,
        templateDirectory: Option[String] = None,
        additionalTemplatesDirectory: Option[String] = None,
        packageName: Option[String] = None
    ) {
      def toDomain: HttpServerTarget = {
        val defaults = RequestValidationSettings()
        HttpServerTarget(
          validation = RequestValidationSettings(
            strict = validation.flatMap(_.strict).getOrElse(defaults.strict),
            extra = validation.flatMap(_.extra_fields).getOrElse(defaults.extra)
          ),
          webFramework = webFramework,
          templateDirectory = templateDirectory,
          additionalTemplatesDirectory = additionalTemplatesDirectory,
          packageName = packageName
        )
      }
    }

    final case class HttpClientTargetJson(
        httpLibrary: Option[String] = None,
        templateDirectory: Option[String] = None,
        additionalTemplatesDirectory: Option[String] = None,
        packageName: Option[String] = None,
        mode: Option[HttpClientMode] = None
    ) {
      def toDomain: HttpClientTarget =
        HttpClientTarget(
          httpLibrary = httpLibrary,
          templateDirectory = templateDirectory,
          additionalTemplatesDirectory = additionalTemplatesDirectory,
          packageName = packageName,
          mode = mode.getOrElse(HttpClientMode.Default)
        )
    }

    final case class HttpServiceOutputEntryJson(
        services: Option[List[String]] = None,
        sourceOutputDir: Option[String] = None,
        testOutputDir: Option[String] = None,
        packageName: Option[String] = None,
        targets: Option[List[HttpOutputTarget]] = None,
        namespaces: Option[List[String]] = None,
        tags: Option[List[String]] = None
    ) {
      def toDomain(hasServer: Boolean, hasClient: Boolean): SqlValidated[HttpServiceOutputEntry] = {
        val servicesFiltered        = services.map(_.filter(_.nonEmpty)).filter(_.nonEmpty)
        val selected                = targets.getOrElse(Nil).toSet
        def invalid(reason: String) =
          SqlValidated.invalid(InvalidPluginConfig(s"smithplates http output entry $reason"))
        if (targets.exists(_.isEmpty) || List(namespaces, tags).flatten.exists(xs =>
            xs.isEmpty || xs.exists(_.isBlank)))
          invalid("requires nonempty targets, namespaces and tags when specified")
        else if (selected(HttpOutputTarget.Server) && !hasServer) invalid("requires http.server for target server")
        else if (selected(HttpOutputTarget.Client) && !hasClient) invalid("requires http.client for target client")
        else if (namespaces.isDefined && selected != Set(HttpOutputTarget.Models))
          invalid("namespaces requires targets [models]; use services to select service outputs")
        else
          (sourceOutputDir, testOutputDir.orElse(Option.when(selected.nonEmpty)("tests"))) match {
            case (Some(src), Some(test)) =>
              HttpServiceOutputEntry(
                services = servicesFiltered,
                sourceOutputDir = src,
                testOutputDir = test,
                packageName = packageName,
                targets = selected,
                namespaces = namespaces.getOrElse(Nil).toSet,
                tags = tags.getOrElse(Nil).toSet
              ).validNel
            case (None, _)               =>
              SqlValidated.invalid(
                InvalidPluginConfig("smithplates http output entry requires `sourceOutputDir`")
              )
            case (_, None)               =>
              SqlValidated.invalid(
                InvalidPluginConfig("smithplates http output entry requires `testOutputDir`")
              )
          }
      }
    }

    final case class HttpLanguageTargetJson(
        server: Option[HttpServerTargetJson] = None,
        client: Option[HttpClientTargetJson] = None,
        rootNamespace: Option[String] = None,
        modelsPackageName: Option[String] = None,
        outputs: List[HttpServiceOutputEntryJson] = Nil,
        namespacePackages: Option[Boolean] = None
    ) {
      def toDomain(languageId: String): SqlValidated[HttpLanguageTarget] =
        if (namespacePackages.isDefined && languageId != "python") {
          SqlValidated.invalid(InvalidPluginConfig("http.namespacePackages is supported only for python"))
        } else if (server.flatMap(_.validation).isDefined && languageId != "python") {
          SqlValidated.invalid(
            InvalidPluginConfig(s"smithplates.$languageId.http.server.validation is supported only for python"))
        } else if (server
            .flatMap(_.validation)
            .flatMap(_.extra_fields)
            .exists(v => !Set("ignore", "allow", "forbid")(v))) {
          SqlValidated.invalid(
            InvalidPluginConfig(
              "smithplates.python.http.server.validation.extra_fields must be ignore, allow or forbid"))
        } else if (server.isEmpty && client.isEmpty) {
          SqlValidated.invalid(
            InvalidPluginConfig("smithplates.http requires `server` and/or `client`")
          )
        } else if (outputs.isEmpty) {
          SqlValidated.invalid(
            InvalidPluginConfig("smithplates.http requires at least one entry in `outputs`")
          )
        } else {
          outputs.traverse(_.toDomain(server.isDefined, client.isDefined)).map { outputEntries =>
            HttpLanguageTarget(
              server = server.map(_.toDomain),
              client = client.map(_.toDomain),
              rootNamespace = rootNamespace,
              modelsPackageName = modelsPackageName,
              outputs = outputEntries,
              namespacePackages = namespacePackages.getOrElse(false)
            )
          }
        }
    }
  }
}
