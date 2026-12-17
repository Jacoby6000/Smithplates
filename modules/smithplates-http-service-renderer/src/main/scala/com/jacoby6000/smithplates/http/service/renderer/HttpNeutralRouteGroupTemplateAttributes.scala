package com.jacoby6000.smithplates.http.service.renderer

import com.jacoby6000.smithplates.codegen.core.Field
import com.jacoby6000.smithplates.codegen.core.Model
import com.jacoby6000.smithplates.codegen.core.ModelId
import com.jacoby6000.smithplates.codegen.core.ModelSet
import com.jacoby6000.smithplates.codegen.core.NeutralType
import com.jacoby6000.smithplates.codegen.core.NeutralType.*
import com.jacoby6000.smithplates.codegen.core.OperationModel
import com.jacoby6000.smithplates.codegen.core.TimestampFormat
import com.jacoby6000.smithplates.codegen.core.TypeResolver
import com.jacoby6000.smithplates.codegen.core.planning.CodegenPlanner
import com.jacoby6000.smithplates.codegen.core.planning.TemplateView
import com.jacoby6000.smithplates.codegen.core.strategy.RenderContext
import com.jacoby6000.smithplates.http.HttpSmithyTypeResolver
import com.jacoby6000.smithplates.http.codegen.HttpApiKeyLocationMeta
import com.jacoby6000.smithplates.http.codegen.HttpAuthAlternativeMeta
import com.jacoby6000.smithplates.http.codegen.HttpAuthSchemeMeta
import com.jacoby6000.smithplates.http.codegen.HttpInputMemberBindingMeta
import com.jacoby6000.smithplates.http.codegen.HttpMeta
import com.jacoby6000.smithplates.http.codegen.HttpOperationBodyBindingMeta
import com.jacoby6000.smithplates.http.codegen.HttpOperationInputMemberMeta
import com.jacoby6000.smithplates.http.codegen.HttpOperationMeta
import com.jacoby6000.smithplates.http.codegen.HttpResponseVariantMeta
import com.jacoby6000.smithplates.http.codegen.HttpServiceMeta
import com.jacoby6000.smithplates.http.model.HttpTimestampFormat
import com.jacoby6000.smithplates.http.service.renderer.HttpNeutralModelTemplateAttributes.internal.containsType
import com.jacoby6000.smithplates.http.service.renderer.HttpNeutralModelTemplateAttributes.internal.jsonMemberNames

/** Neutral [[TemplateView]] helpers for HTTP route-group SSP templates. */
object HttpNeutralRouteGroupTemplateAttributes {
  type RouteGroupView = TemplateView[
    CodegenPlanner.internal.OperationGroupSubject[HttpServiceMeta, HttpOperationMeta],
    HttpMeta
  ]

  def tag(ctx: RouteGroupView): String =
    ctx.subject.tag

  def operations(ctx: RouteGroupView): List[OperationModel[HttpOperationMeta]] =
    ctx.subject.operations

  /** Operations in this route group that are not WebSocket endpoints. REST route/client templates render only these;
    * WebSocket operations are handled by dedicated templates.
    */
  def restOperations(ctx: RouteGroupView): List[OperationModel[HttpOperationMeta]] =
    operations(ctx).filterNot(_.meta.feature.websocket.isDefined)

  def websocketOperations(ctx: RouteGroupView): List[OperationModel[HttpOperationMeta]] =
    operations(ctx).filter(_.meta.feature.websocket.isDefined)

  def operationAuthAlternatives(operation: OperationModel[HttpOperationMeta]): List[HttpAuthAlternativeMeta] =
    HttpNeutralServiceTemplateAttributes.operationAuthAlternatives(operation)

  def operationIsPublic(operation: OperationModel[HttpOperationMeta]): Boolean =
    HttpNeutralServiceTemplateAttributes.operationIsPublic(operation)

  def operationHasOptionalAuth(operation: OperationModel[HttpOperationMeta]): Boolean =
    HttpNeutralServiceTemplateAttributes.operationHasOptionalAuth(operation)

  def operationRequiresAuth(operation: OperationModel[HttpOperationMeta]): Boolean =
    HttpNeutralServiceTemplateAttributes.operationRequiresAuth(operation)

  def operationUsesAuth(operation: OperationModel[HttpOperationMeta]): Boolean =
    operationHasOptionalAuth(operation) || operationRequiresAuth(operation)

  def routeGroupUsesAuth(ctx: RouteGroupView): Boolean =
    restOperations(ctx).exists(operation => operationUsesAuth(operation))

  def serviceConfiguresAuth(ctx: RouteGroupView): Boolean =
    ctx.subject.service.meta.feature.authSchemes.nonEmpty

  def operationSupportsCookieAuth(
      ctx: RouteGroupView,
      operation: OperationModel[HttpOperationMeta]
  ): Boolean = {
    val cookieSchemeIds = ctx.subject.service.meta.feature.authSchemes.collect {
      case scheme: HttpAuthSchemeMeta.Cookie =>
        HttpNeutralServiceTemplateAttributes.authSchemeId(scheme)
    }.toSet
    HttpNeutralServiceTemplateAttributes.operationAuthSchemeIds(operation).exists(cookieSchemeIds.contains)
  }

  def routeGroupAuthUsesQuery(ctx: RouteGroupView): Boolean = {
    val querySchemeIds = ctx.subject.service.meta.feature.authSchemes.collect {
      case HttpAuthSchemeMeta.ApiKey(id, _, HttpApiKeyLocationMeta.Query, _) =>
        HttpNeutralServiceTemplateAttributes.modelIdValue(id)
    }.toSet
    restOperations(ctx).exists(operation =>
      HttpNeutralServiceTemplateAttributes.operationAuthSchemeIds(operation).exists(querySchemeIds.contains))
  }

  def operationAuthTypeAnnotation(operation: OperationModel[HttpOperationMeta]): String =
    if (operationHasOptionalAuth(operation)) "AuthContext | None" else "AuthContext"

  def operationAuthenticateFunction(operation: OperationModel[HttpOperationMeta]): String =
    if (operationHasOptionalAuth(operation)) "authenticate_optional_request" else "authenticate_required_request"

  def packageName(ctx: RouteGroupView): String =
    ctx.conventions.packageName(ctx.subject.service.id.namespace)

  def serviceModuleName(ctx: RouteGroupView): String =
    ctx.conventions.memberName(ctx.subject.service.id.name)

  def servicePackageName(ctx: RouteGroupView): String =
    s"${packageName(ctx)}${ctx.conventions.packageSeparator}${serviceModuleName(ctx)}"

  def namespaceModuleDir(ctx: RouteGroupView): String = {
    val namespace = ctx.subject.service.id.namespace
    val dir       = namespace.split('.').filter(_.nonEmpty).mkString("/")
    s"${ctx.conventions.rootNamespaceDir}/$dir"
  }

  def serviceModuleDir(ctx: RouteGroupView): String =
    s"${namespaceModuleDir(ctx)}/${serviceModuleName(ctx)}"

  def operationMethodName(ctx: RouteGroupView, operationName: String): String =
    ctx.conventions.functionName(operationName)

  def protocolClassName(tag: String): String =
    HttpNeutralServiceTemplateAttributes.protocolClassName(tag)

  def clientClassName(tag: String): String =
    HttpNeutralServiceTemplateAttributes.clientClassName(tag)

  def modelTypeImportModule(ctx: RouteGroupView, typeName: String): String =
    ctx.usedTypes
      .find(model => ctx.conventions.className(model.id) == typeName)
      .map(model => ctx.conventions.modulePath(model.id))
      .orElse {
        ctx.subject.service.meta.feature.modelNamespaces.get(typeName).map { namespace =>
          ctx.conventions.modulePath(ModelId(namespace, typeName))
        }
      }
      .getOrElse {
        val moduleBase =
          ctx.conventions.fileStem(ModelId("", typeName))
        s"${packageName(ctx)}.$moduleBase"
      }

  def routeGroupUsesHeaderBinding(ctx: RouteGroupView): Boolean =
    operations(ctx).exists(_.meta.feature.inputMembers.exists(internal.isHeaderBinding))

  def routeGroupUsesPathBinding(ctx: RouteGroupView): Boolean =
    operations(ctx).exists(_.meta.feature.inputMembers.exists(internal.isPathLabelBinding))

  def routeGroupUsesQueryBinding(ctx: RouteGroupView): Boolean =
    operations(ctx).exists(_.meta.feature.inputMembers.exists(internal.isQueryBinding))

  def routeGroupHasBody(ctx: RouteGroupView): Boolean =
    operations(ctx).exists(operation => internal.operationHasBody(operation.meta.feature))

  def routeGroupNeedsDecimalImport(ctx: RouteGroupView): Boolean = {
    val resolver = internal.typeResolver(ctx)
    restOperations(ctx).exists { op =>
      val bound = internal.flattenedMemberNames(op).toSet
      internal.inputFields(ctx, op).exists(f => bound(f.name) && containsType(f.tpe, BigDecimalT, resolver))
    }
  }

  def routeGroupNeedsDatetimeImport(ctx: RouteGroupView): Boolean = {
    val resolver = internal.typeResolver(ctx)
    restOperations(ctx).exists(operation =>
      operation.meta.feature.inputMembers.exists(member =>
        containsType(internal.wireType(member), TimestampT(TimestampFormat.DateTime), resolver)))
  }

  def operationImportedModelNames(
      ctx: RouteGroupView,
      operation: OperationModel[HttpOperationMeta]
  ): List[String] = {
    val knownModelNames       = internal.modelNameSet(ctx)
    val feature               = operation.meta.feature
    val variantTypes          = feature.responseVariants
      .filterNot(v => feature.responseBlob.isDefined && v.statusCode == feature.successStatus)
      .map(_.variantTypeName)
      .filterNot(_ == "__empty__")
    val inputMemberModelTypes =
      feature.inputMembers
        .filter(m => feature.requestBlob.isEmpty || isRouteParameter(m))
        .flatMap(member => internal.referencedModelNames(member.typeName, knownModelNames))
    val bodyTypes             = if (feature.requestBlob.isDefined) Nil else internal.operationBodyModelNames(feature)
    (bodyTypes ++ variantTypes ++ inputMemberModelTypes).distinct.sorted
  }

  def clientOperationImportedModelNames(
      ctx: RouteGroupView,
      operation: OperationModel[HttpOperationMeta]
  ): List[String] = {
    val operationModelNames = operationImportedModelNames(ctx, operation)
    val clientVariantTypes  = ctx.subject.service.meta.feature.serviceErrors.map(_.responseVariant.variantTypeName)
    (operationModelNames ++ clientVariantTypes).distinct.sorted
  }

  def clientResponseVariants(
      ctx: RouteGroupView,
      operation: OperationModel[HttpOperationMeta]
  ): List[HttpResponseVariantMeta] =
    HttpNeutralServiceTemplateAttributes.internal.mergeResponseVariants(
      operation.meta.feature.responseVariants,
      ctx.subject.service.meta.feature.serviceErrors
    )

  def httpMemberTypeAnnotation(
      ctx: RouteGroupView,
      member: HttpOperationInputMemberMeta,
      required: Boolean
  ): String =
    if (required) {
      internal.renderMemberType(ctx, member)
    } else {
      s"${internal.renderMemberType(ctx, member)} | None"
    }

  def isRouteParameter(member: HttpOperationInputMemberMeta): Boolean =
    member.binding match {
      case HttpInputMemberBindingMeta.Payload => false
      case _                                  => true
    }

  def documentBodyInputShape(operation: OperationModel[HttpOperationMeta]): Option[String] =
    operation.meta.feature.bodyBinding match {
      case HttpOperationBodyBindingMeta.Document(inputShapeName) => Some(inputShapeName)
      case nested: HttpOperationBodyBindingMeta.NestedDocument   => Some(nested.inputShapeName)
      case _                                                     => None
    }

  /** The FastAPI body parameter (name, type) for ``Document`` and ``NestedDocument`` body bindings. For ``Document``
    * the parameter is the input shape (e.g. ``create_project_input: CreateProjectInput``). For ``NestedDocument`` the
    * parameter is the payload target (e.g. ``body: ProjectCreateRequest``) because ``@nestedProperties`` flattens the
    * target's fields to the document root.
    */
  def documentBodyParameter(
      ctx: RouteGroupView,
      operation: OperationModel[HttpOperationMeta]
  ): Option[(String, String)] =
    operation.meta.feature.bodyBinding match {
      case HttpOperationBodyBindingMeta.Document(inputShapeName) =>
        Some((routeParameterName(ctx, inputShapeName), inputShapeName))
      case nested: HttpOperationBodyBindingMeta.NestedDocument   =>
        Some((routeParameterName(ctx, nested.payloadMemberName), nested.payloadTargetShapeName))
      case _                                                     => None
    }

  def bodyBindingMembers(operation: OperationModel[HttpOperationMeta]): List[HttpOperationInputMemberMeta] =
    internal.bodyBindingMembers(operation.meta.feature)

  def bodyMemberTypeAnnotation(
      ctx: RouteGroupView,
      operation: OperationModel[HttpOperationMeta],
      member: HttpOperationInputMemberMeta,
      streamType: Option[String] = None
  ): String =
    if (operation.meta.feature.requestBlob.isDefined) {
      val tpe = streamType.getOrElse("bytes")
      if (member.required) tpe else s"$tpe | None"
    } else
      internal
        .inputFields(ctx, operation)
        .find(_.name == member.name)
        .map { field =>
          val tpe = if (member.required) HttpNeutralModelTemplateAttributes.valueType(field) else optional(field.tpe)
          internal.renderInputType(ctx, tpe)
        }
        .getOrElse(httpMemberTypeAnnotation(ctx, member, member.required))

  def documentBodyRequired(operation: OperationModel[HttpOperationMeta]): Boolean =
    operation.meta.feature.inputMembers.exists(_.required)

  def responseTypeName(operation: OperationModel[HttpOperationMeta]): String =
    operation.meta.feature.responseVariants.find(_.statusCode == operation.meta.feature.successStatus) match {
      case None                                                     => "None"
      case Some(_) if operation.meta.feature.responseBlob.isDefined => "bytes"
      case Some(variant) if variant.variantTypeName == "__empty__"  => "None"
      case Some(variant)                                            => variant.variantTypeName
    }

  def operationProtocolReturnType(operation: OperationModel[HttpOperationMeta]): String =
    internal.returnType(operation.meta.feature, operation.meta.feature.responseVariants, "AsyncIterable[bytes]")

  def operationServiceCallExpression(
      ctx: RouteGroupView,
      operation: OperationModel[HttpOperationMeta],
      payload: Option[String => String] = None,
      services: String = "services",
      auth: String = "auth"
  ): String = {
    val args   = internal.operationCallArgumentList(ctx, operation, payload, auth)
    val target =
      s"$services.${HttpNeutralServiceTemplateAttributes.apiModuleName(tag(ctx))}.${operationMethodName(ctx, operation.id.name)}"
    if (args.length <= 2) {
      s"await $target(${args.mkString(", ")})"
    } else {
      s"await $target(\n            ${args.mkString(",\n            ")},\n        )"
    }
  }

  def clientMethodParameters(
      ctx: RouteGroupView,
      operation: OperationModel[HttpOperationMeta],
      streamType: Option[String] = None
  ): List[String] = {
    val feature      = operation.meta.feature
    val routeMembers =
      feature.inputMembers.filter(isRouteParameter).filterNot(m => feature.signatureMember.contains(m.name))
    val bodyParams   = feature.bodyBinding match {
      case HttpOperationBodyBindingMeta.Document(inputShapeName) =>
        List(s"${routeParameterName(ctx, inputShapeName)}: $inputShapeName")
      case HttpOperationBodyBindingMeta.Members(members)         =>
        members.map { member =>
          val annotation = bodyMemberTypeAnnotation(ctx, operation, member, streamType)
          s"${routeParameterName(ctx, member.name)}: $annotation"
        }
      case nested: HttpOperationBodyBindingMeta.NestedDocument   =>
        val suffix = if (documentBodyRequired(operation)) "" else " | None = None"
        List(s"${routeParameterName(ctx, nested.payloadMemberName)}: ${nested.payloadTargetShapeName}$suffix")
      case HttpOperationBodyBindingMeta.None                     =>
        Nil
    }
    // Preserve positional calls. A default cannot precede a non-default body, header or query argument.
    val lastRequired =
      if (bodyParams.nonEmpty) routeMembers.size
      else routeMembers.lastIndexWhere(m => m.required || !internal.isQueryBinding(m))
    val routeParams  = routeMembers.zipWithIndex.map { case (member, index) =>
      val default = if (index > lastRequired) " = None" else ""
      s"${routeParameterName(ctx, member.name)}: ${httpMemberTypeAnnotation(ctx, member, member.required)}$default"
    }
    routeParams ++ bodyParams ++ feature.signatureMember.map(name =>
      s"${routeParameterName(ctx, name)}: str | None = None")
  }

  def clientMethodReturnType(
      ctx: RouteGroupView,
      operation: OperationModel[HttpOperationMeta],
      streamType: String = "bytes"
  ): String = {
    val variants = PythonClientBindings.variants(operation, clientResponseVariants(ctx, operation))
    internal.returnType(operation.meta.feature, variants, streamType)
  }

  def clientRequestUrlExpression(
      ctx: RouteGroupView,
      operation: OperationModel[HttpOperationMeta],
      local: String => String = identity
  ): String = {
    val pathMembers     =
      operation.meta.feature.inputMembers.filter(member => internal.isPathLabelBinding(member))
    val interpolatedUri =
      pathMembers.foldLeft(operation.meta.feature.uriPattern) { case (uri, member) =>
        val encoded = "{" + local("_encoded_" + routeParameterName(ctx, member.name)) + "}"
        uri
          .replace("{" + member.name + "+}", encoded)
          .replace("{" + member.name + "}", encoded)
      }
    s"f\"{self._base_url}$interpolatedUri\""
  }

  def clientRequestPathLabelsBlock(
      ctx: RouteGroupView,
      operation: OperationModel[HttpOperationMeta],
      local: String => String = identity
  ): String =
    operation.meta.feature.inputMembers
      .filter(member => internal.isPathLabelBinding(member))
      .map { member =>
        val parameter = routeParameterName(ctx, member.name)
        val greedy    = operation.meta.feature.uriPattern.contains("{" + member.name + "+}")
        val argument  = if (greedy) s"$parameter, greedy=True" else parameter
        s"        ${local("_encoded_" + parameter)} = _encode_path_label($argument)"
      }
      .mkString("\n")

  def hasQuerySignature(operation: OperationModel[HttpOperationMeta]): Boolean = {
    val feature = operation.meta.feature
    feature.inputMembers.exists(m => feature.signatureMember.contains(m.name) && internal.isQueryBinding(m))
  }

  def clientBuildsQuery(operation: OperationModel[HttpOperationMeta]): Boolean =
    operationUsesAuth(operation) || operation.meta.feature.inputMembers.exists(internal.isQueryBinding)

  def clientPassesQueryMapping(operation: OperationModel[HttpOperationMeta]): Boolean = {
    val feature = operation.meta.feature
    clientBuildsQuery(operation) &&
    (feature.signatureMember.isDefined || feature.requestBlob.isDefined || feature.responseBlob.isDefined)
  }

  def clientEncodesQuery(operation: OperationModel[HttpOperationMeta]): Boolean =
    clientBuildsQuery(operation) && !clientPassesQueryMapping(operation)

  def clientRequestQueryParamsBlock(
      ctx: RouteGroupView,
      operation: OperationModel[HttpOperationMeta],
      local: String => String = identity
  ): String = {
    val url          = local("request_url")
    val urlLine      = s"        $url = ${clientRequestUrlExpression(ctx, operation, local)}"
    val params       = local("query_params")
    val mapping      = clientPassesQueryMapping(operation)
    val authParams   = if (mapping) local("auth_params") else params
    val query        = local("query_string")
    val item         = local("value")
    val queryMembers = operation.meta.feature.inputMembers.filter(member => internal.isQueryBinding(member))
    if (!clientBuildsQuery(operation)) {
      return urlLine
    }
    val lines        = queryMembers.flatMap { member =>
      val wireName                          = member.binding match {
        case HttpInputMemberBindingMeta.Query(name) => name
        case _                                      => member.name
      }
      val key                               = io.circe.Json.fromString(wireName).noSpaces
      val parameter                         = routeParameterName(ctx, member.name)
      def serialized(value: String): String = member.timestampFormat match {
        case Some(HttpTimestampFormat.EpochSeconds) =>
          s"_serialize_query_value($value, timestamp_format=\"epoch-seconds\")"
        case Some(HttpTimestampFormat.HttpDate)     => s"_serialize_query_value($value, timestamp_format=\"http-date\")"
        case _                                      => s"_serialize_query_value($value)"
      }
      val append                            =
        if (mapping) {
          val values =
            if (member.typeName.startsWith("List[")) s"${serialized(item)} for $item in $parameter"
            else serialized(parameter)
          List(s"        $params[$key] = [$values]")
        } else if (member.typeName.startsWith("List[")) {
          List(
            s"        for $item in $parameter:",
            s"            $params.append(($key, ${serialized(item)}))"
          )
        } else {
          List(
            s"        $params.append(",
            s"            ($key, ${serialized(parameter)})",
            "        )"
          )
        }
      if (member.required) append else s"        if $parameter is not None:" +: append.map("    " + _)
    }
    val authLines    =
      if (operationUsesAuth(operation)) {
        Option.when(mapping)(s"        $authParams: list[tuple[str, str]] = []").toList ++ List(
          "        apply_operation_auth(",
          s"            OPERATION_AUTH_BINDINGS[\"${operationMethodName(ctx, operation.id.name)}\"],",
          "            self._auth_provider,",
          s"            ${local("headers")},",
          s"            $authParams,",
          "        )"
        ) ++ Option.when(mapping) {
          val key = local("auth_key")
          s"        for $key, $item in $authParams:\n            $params.setdefault($key, []).append($item)"
        }
      } else {
        Nil
      }
    (
      List(
        if (mapping) s"        $params: dict[str, list[str]] = {}"
        else s"        $params: list[tuple[str, str]] = []") ++
        lines ++
        authLines ++
        (if (mapping) List(urlLine)
         else
           List(
             s"        $query = urlencode($params, quote_via=quote)",
             urlLine,
             s"        if $query:",
             s"            $url = f\"{$url}?{$query}\""
           ))
    ).mkString("\n")
  }

  def clientRequestHeadersBlock(
      ctx: RouteGroupView,
      operation: OperationModel[HttpOperationMeta],
      headers: String = "headers"
  ): String = {
    val headerMembers =
      operation.meta.feature.inputMembers.filter(member => internal.isHeaderBinding(member))
    if (headerMembers.isEmpty && !operationUsesAuth(operation)) {
      s"        $headers: dict[str, str] | None = None"
    } else {
      val assignmentLines =
        headerMembers.map { member =>
          val headerName = member.binding match {
            case HttpInputMemberBindingMeta.Header(name) => name
            case _                                       => member.name
          }
          val paramName  = routeParameterName(ctx, member.name)
          val key        = io.circe.Json.fromString(headerName).noSpaces
          if (member.required) {
            s"        $headers[$key] = str($paramName)"
          } else {
            s"""        if $paramName is not None:
            |            $headers[$key] = str($paramName)""".stripMargin
          }
        }
      (s"        $headers: dict[str, str] = {}" +: assignmentLines).mkString("\n")
    }
  }

  def clientRequestJsonArgument(
      ctx: RouteGroupView,
      operation: OperationModel[HttpOperationMeta],
      defaults: Set[String] = Set.empty,
      adapter: String = "_body_adapter",
      exclusions: Option[String] = None
  ): String = {
    def options(value: String): String = clientDumpOptions(operation, value, exclusions)
    operation.meta.feature.bodyBinding match {
      case HttpOperationBodyBindingMeta.None                     =>
        ""
      case HttpOperationBodyBindingMeta.Document(inputShapeName) =>
        val paramName = routeParameterName(ctx, inputShapeName)
        s", json=$paramName.model_dump(mode=\"json\", ${options(paramName)})"
      case HttpOperationBodyBindingMeta.Members(members)         =>
        val value = if (members.size == 1) {
          routeParameterName(ctx, members.head.name)
        } else {
          val names = jsonMemberNames(internal.inputFields(ctx, operation))
          members
            .map { member =>
              val param = routeParameterName(ctx, member.name)
              val entry = s"${io.circe.Json.fromString(names(member.name)).noSpaces}: $param"
              if (defaults(member.name)) s"**({$entry} if $param is not None else {})" else entry
            }
            .mkString("{\n                    ", ",\n                    ", "\n                }")
        }
        s""", json=$adapter.dump_python(
            |                $value, mode="json", ${options(value)}
            |            )""".stripMargin
      case nested: HttpOperationBodyBindingMeta.NestedDocument   =>
        val paramName = routeParameterName(ctx, nested.payloadMemberName)
        val value     = s"""$paramName.model_dump(mode="json", ${options(paramName)})"""
        if (documentBodyRequired(operation)) s", json=$value"
        else s",\n            json=$value if $paramName is not None else None"
    }
  }

  def clientDumpOptions(
      operation: OperationModel[HttpOperationMeta],
      value: String,
      exclusions: Option[String]
  ): String = {
    val omitUnset = operation.meta.traits.exists(_.id == ModelId("smithplates.codegen.http", "omitUnset"))
    val exclude   = exclusions.fold("exclude_none=True")(fn => s"exclude=$fn($value)")
    val unset     = if (omitUnset) ", exclude_unset=True" else ""
    s"by_alias=True, $exclude$unset"
  }

  def routeParameterName(ctx: RouteGroupView, name: String): String =
    ctx.conventions.memberName(name)

  def memberName(ctx: RouteGroupView, smithyName: String): String =
    routeParameterName(ctx, smithyName)

  /** Internal implementation surface — not part of the stable API; subject to change without notice. */
  object internal {
    def returnType(feature: HttpOperationMeta, variants: List[HttpResponseVariantMeta], streamType: String): String = {
      val types = variants
        .filterNot(_.variantTypeName == "__empty__")
        .map { variant =>
          if (variant.statusCode != feature.successStatus) variant.variantTypeName
          else feature.responseBlob.fold(variant.variantTypeName)(blob => if (blob.streaming) streamType else "bytes")
        }
        .distinct
      val empty = variants.exists(v =>
        (v.statusCode == feature.successStatus || v.statusCode == 204) && v.variantTypeName == "__empty__")
      (types ++ Option.when(empty || types.isEmpty)("None")).mkString(" | ")
    }

    def renderInputType[S](ctx: TemplateView[S, HttpMeta], tpe: NeutralType): String =
      ctx.typeRenderer.render(tpe, RenderContext(typeResolver(ctx), ctx.conventions))

    def inputFields[S](ctx: TemplateView[S, HttpMeta], operation: OperationModel[HttpOperationMeta]): List[Field] =
      operation.input
        .flatMap(ref => ctx.resolutionModels.find(_.id == ref.id))
        .flatMap(_.asStructure)
        .toList
        .flatMap(_.fields)

    def modelsPackageName(ctx: RouteGroupView): String =
      s"${packageName(ctx)}.models"

    def modelNameSet(ctx: RouteGroupView): Set[String] =
      ctx.usedTypes.collect { case model: Model[?] =>
        ctx.conventions.className(model.id)
      }.toSet

    def referencedModelNames(typeName: String, knownNames: Set[String]): List[String] =
      if (typeName.startsWith("List[")) {
        referencedModelNames(typeName.substring(5, typeName.length - 1), knownNames)
      } else if (typeName.startsWith("Map[String, ")) {
        referencedModelNames(typeName.substring(12, typeName.length - 1), knownNames)
      } else if (knownNames.contains(typeName) || HttpSmithyTypeResolver.isStructureTypeName(typeName)) {
        List(typeName)
      } else {
        Nil
      }

    def isHeaderBinding(member: HttpOperationInputMemberMeta): Boolean =
      member.binding.isInstanceOf[HttpInputMemberBindingMeta.Header]

    def isPathLabelBinding(member: HttpOperationInputMemberMeta): Boolean =
      member.binding == HttpInputMemberBindingMeta.PathLabel

    def isQueryBinding(member: HttpOperationInputMemberMeta): Boolean =
      member.binding.isInstanceOf[HttpInputMemberBindingMeta.Query]

    def operationHasBody(feature: HttpOperationMeta): Boolean =
      feature.bodyBinding match {
        case HttpOperationBodyBindingMeta.None => false
        case _                                 => true
      }

    def flattenedMemberNames(op: OperationModel[HttpOperationMeta]): List[String] = {
      val feature = op.meta.feature
      (feature.inputMembers.filter(isRouteParameter) ++ bodyBindingMembers(feature)).map(_.name)
    }

    def bodyBindingMembers(feature: HttpOperationMeta): List[HttpOperationInputMemberMeta] =
      feature.bodyBinding match {
        case HttpOperationBodyBindingMeta.Members(members) => members
        case _                                             => Nil
      }

    def operationBodyModelNames(feature: HttpOperationMeta): List[String] =
      feature.bodyBinding match {
        case HttpOperationBodyBindingMeta.Document(inputShapeName) => List(inputShapeName)
        case HttpOperationBodyBindingMeta.Members(members)         =>
          members
            .filter(member => HttpSmithyTypeResolver.isStructureTypeName(member.typeName))
            .map(_.typeName)
            .distinct
        case nested: HttpOperationBodyBindingMeta.NestedDocument   =>
          List(nested.inputShapeName, nested.payloadTargetShapeName).distinct
        case HttpOperationBodyBindingMeta.None                     => Nil
      }

    def operationCallArgumentList(
        ctx: RouteGroupView,
        operation: OperationModel[HttpOperationMeta],
        payload: Option[String => String] = None,
        auth: String = "auth"
    ): List[String] = {
      val feature   = operation.meta.feature
      val routeArgs =
        feature.inputMembers
          .filter(member => HttpNeutralRouteGroupTemplateAttributes.isRouteParameter(member))
          .map(member =>
            s"${HttpNeutralRouteGroupTemplateAttributes.routeParameterName(ctx, member.name)}=${HttpNeutralRouteGroupTemplateAttributes.routeParameterName(ctx, member.name)}")
      val bodyArgs  = feature.bodyBinding match {
        case HttpOperationBodyBindingMeta.Document(inputShapeName) =>
          val paramName = HttpNeutralRouteGroupTemplateAttributes.routeParameterName(ctx, inputShapeName)
          List(s"$paramName=$paramName")
        case HttpOperationBodyBindingMeta.Members(members)         =>
          members.map { member =>
            val name  = routeParameterName(ctx, member.name)
            val value = payload.fold(name)(_(member.name))
            s"$name=$value"
          }
        case nested: HttpOperationBodyBindingMeta.NestedDocument   =>
          val inputParamName  = HttpNeutralRouteGroupTemplateAttributes.routeParameterName(ctx, nested.inputShapeName)
          val memberParamName =
            HttpNeutralRouteGroupTemplateAttributes.routeParameterName(ctx, nested.payloadMemberName)
          val wire            = jsonMemberNames(inputFields(ctx, operation))(nested.payloadMemberName)
          val fields          = s"**{${io.circe.Json.fromString(wire).noSpaces}: $memberParamName}"
          List(s"$inputParamName=${nested.inputShapeName}(\n                $fields\n            )")
        case HttpOperationBodyBindingMeta.None                     =>
          Nil
      }
      val authArgs  = if (operationUsesAuth(operation)) List(s"$auth=$auth") else Nil
      authArgs ++ routeArgs ++ bodyArgs
    }

    def renderMemberType(ctx: RouteGroupView, member: HttpOperationInputMemberMeta): String =
      if (member.typeName == "Unit") {
        "None"
      } else {
        ctx.typeRenderer.render(wireType(member), RenderContext(typeResolver(ctx), ctx.conventions))
      }

    def wireType(member: HttpOperationInputMemberMeta): NeutralType =
      toNeutralType(member.typeName, member.timestampFormat)

    def typeResolver[S](ctx: TemplateView[S, HttpMeta]): TypeResolver[HttpMeta] =
      TypeResolver.fromModelSet(ModelSet(if (ctx.resolutionModels.nonEmpty) ctx.resolutionModels else ctx.usedTypes))

    def toNeutralType(typeName: String, timestampFormat: Option[HttpTimestampFormat]): NeutralType =
      if (typeName.startsWith("List[")) {
        val inner = typeName.substring(5, typeName.length - 1)
        ListT(toNeutralType(inner, None))
      } else if (typeName.startsWith("Map[String, ")) {
        val inner = typeName.substring(12, typeName.length - 1)
        MapT(StringT, toNeutralType(inner, None))
      } else {
        typeName match {
          case "String"     => StringT
          case "Integer"    => IntegerT
          case "Long"       => LongT
          case "BigInteger" => BigIntegerT
          case "Float"      => FloatT
          case "Double"     => DoubleT
          case "BigDecimal" => BigDecimalT
          case "Boolean"    => BooleanT
          case "Blob"       => BytesT
          case "Document"   => DocumentT
          case "Timestamp"  =>
            TimestampT(timestampFormat match {
              case Some(HttpTimestampFormat.EpochSeconds) => TimestampFormat.EpochSeconds
              case _                                      => TimestampFormat.DateTime
            })
          case other        => ModelRef(ModelId("", other))
        }
      }

  }
}
