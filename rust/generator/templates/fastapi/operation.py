{% for a in op.adapters %}{{ a.name }}: {{ fw.get("TypeAdapter") }}[{{ a.shared }}] = {{ fw.get("TypeAdapter") }}(
    {{ a.schema }}
)

{% endfor %}{% if !op.fields.is_empty() %}class {{ op.payload }}({{ fw.get("BaseModel") }}, extra={{ extra }}):
{% for field in op.fields %}    {{ field }}
{% endfor %}

{% endif %}@router.{{ op.verb }}(
    "{{ op.path }}",
{% if op.manual %}    openapi_extra={
{% if op.signed %}        "parameters": [{
            "name": {{ op.key }}, "in": "{{ op.location }}", "required": True,
            "schema": {{ op.signature_schema }},
        }],
{% endif %}        "requestBody": {
            "required": {{ op.required }},
{% if op.blob %}            "content": { {{- op.media }}: {"schema": {"type": "string", "format": "binary"}}},
{% else %}            "content": {
                "application/json": {
                    "schema": {
                        "$id": "urn:smithplates:{{ op.namespace }}:{{ op.name }}:request",
                        **{{ op.adapter }}.json_schema(),
{% if op.document %}                        "not": {"type": "null"},
{% endif %}                    },
                },
{% if op.text %}                "text/plain": {"schema": {{ op.adapter }}.json_schema()},
{% endif %}            },
{% endif %}        },
    },
{% endif %}{% if op.response_blob %}    response_class={{ fw.get("Response") }},
    status_code={{ op.status }},
{% endif %}{% if op.default_body %}    dependencies=[{{ fw.get("Depends") }}({{ fw.get("reject_null_body") }})],
{% endif %}    responses={
{% for status in op.statuses %}{% if *status == op.status && op.response_blob %}        {{ status }}: {
            "description": "Response",
            "content": { {{- op.response_media }}: {"schema": {"type": "string", "format": "binary"}}},
        },
{% else %}        {{ status }}: {"description": "Response"},
{% endif %}{% endfor %}    },
    response_model_by_alias=True,
)
{% if s.otel.enabled %}@_otel_server.operation(
    "{{ s.name }}", "{{ op.name }}",
    {{ s.otel.flags }},
)
{% endif %}async def {{ op.method }}(
    {{ fw.get("services") }}: {{ fw.get("Annotated") }}[ApiServices, {{ fw.get("Depends") }}(get_api_services)],
{% if op.auth || op.manual %}    {{ fw.get("request") }}: {{ fw.get("Request") }},
{% endif %}{% if !op.params.is_empty() %}    *,
{% endif %}{% for param in op.params %}    {{ param }},
{% endfor %}) -> {{ op.response }}:
{% if s.otel.enabled && (op.auth || op.signed) %}    with _otel_server.authentication({{ fw.get("request") }}):
{% endif %}{% if op.auth %}{{ op.indent }}{{ op.auth_name }} = await {{ op.authenticate }}(
{{ op.indent }}    {{ fw.get("request") }},
{{ op.indent }}    OPERATION_AUTH_BINDINGS["{{ op.method }}"],
{{ op.indent }}    get_auth_verifier({{ fw.get("request") }}),
{{ op.indent }})
{% endif %}{% if op.signed %}{{ op.indent }}{{ op.signature }}, {{ raw }} = await {{ fw.get("read_signed_body") }}(
{{ op.indent }}    {{ fw.get("request") }}, {{ op.values }},
{{ op.indent }})
{% if !op.signature_adapter.is_empty() %}{{ op.indent }}try:
{{ op.indent }}    {{ op.signature_adapter }}.validate_python({{ op.signature }})
{{ op.indent }}except {{ fw.get("ValidationError") }} as exc:
{{ op.indent }}    raise {{ fw.get("HTTPException") }}(status_code=401, detail="Unauthorized") from exc
{% endif %}{% endif %}{% if op.manual %}{% if op.streaming %}{% if op.optional_blob %}    {{ op.target }} = await {{ fw.get("_optional_stream") }}({{ fw.get("request") }})
{% if !op.limits.is_empty() %}    if {{ op.target }} is not None:
        {{ op.target }} = {{ fw.get("_checked_stream") }}({{ op.target }}, {{ op.limits }})
{% endif %}{% else if !op.limits.is_empty() %}    {{ op.target }} = {{ fw.get("_checked_stream") }}({{ fw.get("request") }}.stream(), {{ op.limits }})
{% else %}    {{ op.target }} = {{ fw.get("request") }}.stream()
{% endif %}{% else %}{% if !op.signed %}    {{ raw }} = await {{ fw.get("read_bounded_body") }}({{ fw.get("request") }})
{% endif %}    try:
        {{ op.target }} = (
{% if op.optional_blob %}            None if not {{ raw }} and "content-type" not in {{ fw.get("request") }}.headers else
{% endif %}{% if op.text %}            {{ op.adapter }}.validate_python({{ raw }})
            if {{ fw.get("request") }}.headers.get("content-type", "").partition(";")[0].strip().lower() == "text/plain" else
{% endif %}{% if !op.default.is_empty() %}            {{ op.adapter }}.validate_python({{ op.default }}) if not {{ raw }} else
{% endif %}            {{ op.adapter }}.validate_python({{ op.value }})
        )
    except {{ fw.get("ValidationError") }} as exc:
        raise {{ fw.get("RequestValidationError") }}([
            {**error, "loc": ("body", *error["loc"])} for error in exc.errors(include_input=False)
        ]) from exc
{% if op.signed && !op.blob %}    if {{ op.target }} is None:
        raise {{ fw.get("RequestValidationError") }}([
            {"type": "missing", "loc": ("body",), "msg": "Signed body cannot be null"}
        ])
{% endif %}{% endif %}{% endif %}{% if s.optional %}    assert {{ fw.get("services") }}.{{ group.module }} is not None
{% endif %}{% if s.otel.traces %}    with _otel_server.handler("{{ s.name }}", "{{ op.name }}"):
        _otel_result = {{ op.call }}
{% endif %}{% if op.response_blob %}    return {{ fw.get("dispatch_blob_response") }}(
        {{ op.result }},
        OPERATION_HTTP_BINDINGS["{{ op.method }}"],
        {{ op.status }},
    )
{% else %}    return {{ fw.get("cast") }}(
        {{ op.response }},
        dispatch_api_response(
            {{ op.result }},
            OPERATION_HTTP_BINDINGS["{{ op.method }}"],
        ),
    )
{% endif %}
