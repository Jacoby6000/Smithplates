package com.jacoby6000.smithplates.http.service.renderer

import com.jacoby6000.smithplates.codegen.core.AppliedTrait
import com.jacoby6000.smithplates.codegen.core.ModelId
import com.jacoby6000.smithplates.codegen.core.NeutralType.ModelRef
import com.jacoby6000.smithplates.codegen.core.NeutralType.StringT
import com.jacoby6000.smithplates.codegen.core.OperationModel
import com.jacoby6000.smithplates.codegen.core.SmithyNodeValue.StringValue
import com.jacoby6000.smithplates.codegen.core.TypeResolver
import com.jacoby6000.smithplates.codegen.core.TypeUsageAnalyzer
import com.jacoby6000.smithplates.codegen.core.planning.TemplateView
import com.jacoby6000.smithplates.http.codegen.HttpMeta
import com.jacoby6000.smithplates.http.codegen.HttpOperationMeta
import com.jacoby6000.smithplates.http.codegen.HttpResponseVariantMeta
import com.jacoby6000.smithplates.http.service.renderer.HttpNeutralModelTemplateAttributes.internal.jsonMemberName
import com.jacoby6000.smithplates.http.service.renderer.HttpNeutralRouteGroupTemplateAttributes as Routes
import com.jacoby6000.smithplates.http.service.renderer.HttpNeutralServiceTemplateAttributes as Services

/** Python client wire policies read from effective Smithy traits. */
object PythonClientBindings {
  final case class FilePart(name: String, filenameMember: String, mediaType: String)

  def usesMemberJson(op: OperationModel[HttpOperationMeta]): Boolean =
    op.meta.feature.requestBlob.isEmpty && op.meta.feature.signatureMember.isEmpty && Routes
      .bodyBindingMembers(op)
      .nonEmpty

  def needsNullMask(resolver: TypeResolver[HttpMeta], op: OperationModel[HttpOperationMeta]): Boolean = {
    val visited                        = scala.collection.mutable.Set.empty[ModelId]
    def marked(ref: ModelRef): Boolean =
      visited.add(ref.id) && resolver.resolve(ref).exists { model =>
        model.asStructure.exists(
          _.fields.exists(_.traits.exists(_.id == ModelId("smithplates.codegen.http", "explicitNull")))) ||
        TypeUsageAnalyzer.default.usedTypes(model).exists(marked)
      }
    op.meta.feature.signatureMember.isEmpty && op.meta.feature.requestBlob.isEmpty &&
    Routes.internal.operationHasBody(op.meta.feature) && op.input.exists(marked)
  }

  def multipart[S](ctx: TemplateView[S, HttpMeta], op: OperationModel[HttpOperationMeta]): Option[FilePart] = {
    val fields  = Routes.internal.inputFields(ctx, op)
    val feature = op.meta.feature
    fields.flatMap { field =>
      field.traits.collect {
        case AppliedTrait(ModelId("smithplates.codegen.http", "multipartFile"), StringValue(filename), _) =>
          val blob  = feature.requestBlob.filterNot(_.streaming).getOrElse {
            throw new IllegalArgumentException(s"${op.id}: @multipartFile requires a non-streaming blob payload")
          }
          val valid =
            feature.inputMembers.exists(m => m.name == filename && m.required && Routes.isRouteParameter(m)) &&
              fields
                .find(_.name == filename)
                .exists(f =>
                  Routes.internal
                    .typeResolver(ctx)
                    .underlying(HttpNeutralModelTemplateAttributes.valueType(f)) == StringT)
          require(valid, s"${op.id}: @multipartFile requires a required string route member '$filename'")
          FilePart(jsonMemberName(field.name, field.traits), filename, blob.mediaType)
      }
    }.headOption
  }

  def variants(
      op: OperationModel[HttpOperationMeta],
      modeled: List[HttpResponseVariantMeta]
  ): List[HttpResponseVariantMeta] =
    if (op.meta.traits.exists(_.id == ModelId("smithplates.codegen.http", "emptySuccess")) &&
      !modeled.exists(_.statusCode == 204)) {
      modeled :+ HttpResponseVariantMeta("__empty__", 204)
    } else modeled

  def jsonRoots(ctx: Services.ServiceView): List[(String, String)] = {
    val resolver = Routes.internal.typeResolver(ctx)
    Services
      .restOperations(ctx)
      .flatMap { op =>
        val feature = op.meta.feature
        val json    = Services
          .clientResponseVariants(ctx, op)
          .filterNot(v => feature.responseBlob.isDefined && v.statusCode == feature.successStatus)
        json.flatMap { variant =>
          val fields = variant.modelShapeId
            .flatMap(id => resolver.resolve(ModelRef(id)))
            .flatMap(_.asStructure)
            .toList
            .flatMap(_.fields)
          val body   = fields.filterNot(f => variant.headerBindings.exists(_._1 == f.name))
          body.collect {
            case field
                if field.traits.exists(t =>
                  t.id == ModelId("smithplates.codegen.http", "jsonRoot") || t.id == ModelId(
                    "smithy.api",
                    "httpPayload")) =>
              require(body.size == 1, s"${op.id}: a JSON root must be the only response body member")
              variant.variantTypeName -> jsonMemberName(field.name, field.traits)
          }
        }
      }
      .distinct
      .sorted
  }
}
