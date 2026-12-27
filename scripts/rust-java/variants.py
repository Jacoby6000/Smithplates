"""Build isolated, fully validated counterparts of the historical exceptions."""

import ast
import csv
import json
import re
import subprocess


PAYLOAD = "HttpMethodSemantics.UnexpectedPayload"
FRAME_INPUTS = ("ChatStream", "SendRoomMessage")
REDIRECTS = {
    "http-fastapi-output-bindings-api": ("asset_api", "assets", "/assets/{id}/content"),
    "http-fastapi-resource-custom-operations-api": (
        "project_api",
        "project_assets",
        "/projects/{projectId}/assets/{assetId}/content",
    ),
}


def websocket(text, case, smithy, traits):
    text = text.replace(
        "input: ClientMessage", "input := { @required message: ClientMessage }"
    )
    text = text.replace("output: ServerMessage", "output: ServerFrame")
    text += "\nstructure ServerFrame { @required message: ServerMessage }\n"

    # Smithy interprets the frame fields as a GET body before the upgrade.
    control = case / "unsuppressed.smithy"
    control.write_text(text)
    events = case / "unsuppressed.csv"
    with events.open("w") as out, (case / "unsuppressed.log").open("w") as log:
        result = subprocess.run(
            [
                smithy,
                "validate",
                "--no-config",
                "--no-color",
                "--severity",
                "DANGER",
                "--format",
                "csv",
                traits,
                control,
            ],
            stdout=out,
            stderr=log,
        )
    with events.open(newline="") as stream:
        actual = sorted(
            (r["severity"], r["id"], r["shape"]) for r in csv.DictReader(stream)
        )
    expected = [("DANGER", PAYLOAD, f"example#{op}") for op in FRAME_INPUTS]
    if result.returncode != 1 or actual != expected:
        raise ValueError(f"expected {expected}, got {actual}; see {events.name}")
    for op in FRAME_INPUTS:
        text += f'\napply {op} @suppress(["{PAYLOAD}"])\n'
    return text


def prepare(name, source, case, smithy, traits):
    (original,) = source.glob("*.smithy")
    text = original.read_text()
    if name.startswith("sql-"):
        text = text.replace("output: String", "output := { @required id: String }")
        text = text.replace(
            "output: Boolean", "output := { @required changed: Boolean }"
        )
    elif name.endswith("-websocket-api"):
        text = websocket(text, case, smithy, traits)
    elif name in REDIRECTS:
        text = text.replace("code: 302", "code: 200")
    elif name == "http-fastapi-httpx-combined-api":
        text = text.replace(
            "@uniqueItems\n@length(min: 1)\nlist Packages",
            "@length(min: 1)\nlist Packages",
        )
    elif name == "http-httpx-mixed-input-bindings-api":
        text = text.replace(
            '@timestampFormat("http-date")\n    @httpQuery("window")',
            '@httpQuery("window")',
        )
        text = text.replace(
            "list TimestampList {",
            'list TimestampList {\n    @timestampFormat("http-date")',
        )
    else:
        raise ValueError(f"no validated variant for {name}")
    variant = case / "variant.smithy"
    variant.write_text(text)
    return variant


def require(path, *fragments):
    text = " ".join(path.read_text().split())
    for fragment in fragments:
        if fragment not in text:
            raise ValueError(f"{path.name}: missing {fragment!r}")


def wrapper(shapes, name, member, target):
    shape = shapes[f"example#{name}"]
    expected = {member: {"target": target, "traits": {"smithy.api#required": {}}}}
    if shape["type"] != "structure" or shape["members"] != expected:
        raise ValueError(f"expected {name} with required {member}: {target}")


def methods(path):
    module = ast.parse(path.read_text(), filename=str(path))
    return {
        method.name: method
        for cls in module.body
        if isinstance(cls, ast.ClassDef)
        for method in cls.body
        if isinstance(method, ast.AsyncFunctionDef)
    }


def sql(shapes, root):
    (models,) = (root / "models").glob("*_models.py")
    (protocol,) = root.glob("*_protocol.py")
    (sqlite,) = (root / "sqlite").glob("*_aiosqlite.py")
    (postgres,) = (root / "postgres").glob("*_psycopg.py")
    services = {path: methods(path) for path in (protocol, sqlite, postgres)}
    changes = []
    for key, shape in shapes.items():
        if shape["type"] != "operation":
            continue
        traits = shape.get("traits", {})
        if "smithplates.codegen.sql#sqlDeriveInsert" in traits:
            field, scalar, annotation = "id", "String", "str"
            values = {"_read_str_col(named_row, 'id')", "_read_str_col(row, 'id')"}
        elif (
            "smithplates.codegen.sql#sqlDeriveUpdate" in traits
            or "smithplates.codegen.sql#sqlDeriveDelete" in traits
        ):
            field, scalar, annotation = "changed", "Boolean", "bool"
            # Writes with RETURNING test the fetched row instead of the count.
            values = {"row is not None", "cursor.rowcount > 0", "cur.rowcount > 0"}
        else:
            continue
        operation = key.split("#")[1]
        output = operation + "Output"
        method = re.sub(r"(?<!^)(?=[A-Z])", "_", operation).lower()
        if shape["output"]["target"] != f"example#{output}":
            raise ValueError(f"{key}: expected {output}")
        wrapper(shapes, output, field, f"smithy.api#{scalar}")
        require(models, f"class {output}: {field}: {annotation}")
        expected = {f"{output}({field}={value})" for value in values}
        for path, service in services.items():
            function = service[method]
            if not function.returns or ast.unparse(function.returns) != output:
                raise ValueError(f"{path.name}: expected {method} to return {output}")
            if path != protocol and not any(
                isinstance(node, ast.Return)
                and node.value
                and ast.unparse(node.value) in expected
                for node in ast.walk(function)
            ):
                raise ValueError(f"{path.name}: missing {output} with derived {field}")
        changes.append(f"{scalar} -> {output}.{field}")
    if not changes:
        raise ValueError("no derived writes found")
    return ", ".join(changes)


def frames(language, shapes, root):
    wrapper(shapes, "ChatStreamInput", "message", "example#ClientMessage")
    wrapper(shapes, "ServerFrame", "message", "example#ServerMessage")
    watch = "WatchChannel" if language == "python" else "WatchRoom"
    for op in (*FRAME_INPUTS, watch):
        operation = shapes[f"example#{op}"]
        traits = operation["traits"]
        if (
            operation["output"]["target"] != "example#ServerFrame"
            or traits["smithy.api#http"]["method"] != "GET"
        ):
            raise ValueError(f"{op}: expected GET with ServerFrame output")
        if traits.get("smithy.api#suppress", []) != (
            [PAYLOAD] if op in FRAME_INPUTS else []
        ):
            raise ValueError(f"{op}: unexpected suppressions")
    if language == "python":
        require(root / "chat_stream_input.py", "message: ClientMessage = Field(...)")
        require(root / "server_frame.py", "message: ServerMessage = Field(...)")
        require(
            root / "chat_api/websocket_routes.py",
            '@websocket_router.websocket("/chat")',
            '@websocket_router.websocket("/rooms/{room_id}/send")',
            '@websocket_router.websocket("/channels/{channel}")',
            "message: ChatStreamInput,",
            "message: ServerFrame,",
        )
        require(
            root / "chat_api/client/websocket_client.py",
            "send(self, message: ChatStreamInput)",
            "receive(self) -> ServerFrame:",
        )
        rest = root / "chat_api/apis/rooms_api.py"
        require(rest, '@router.get( "/rooms",')
    else:
        require(root / "chatStreamInput.ts", "message: ClientMessage;")
        require(root / "serverFrame.ts", "message: ServerMessage;")
        require(
            root / "chatApi/clients/websocketClient.ts",
            "new WebSocket(`${this.baseUrl}/chat`)",
            "/rooms/${encodeRfc3986(String(roomId))}/send",
            "/rooms/${encodeRfc3986(String(roomId))}/watch",
            "send(message: ChatStreamInput)",
            "serializeChatStreamInput(message)",
            "onMessage(handler: (message: ServerFrame)",
            "parseServerFrame(JSON.parse(data))",
        )
        rest = root / "chatApi/clients/roomsClient.ts"
        require(rest, "`${this.baseUrl}/rooms`", 'method: "GET"')
    if re.search(r"/(chat|send|watch)\b|/channels/", rest.read_text()):
        raise ValueError(f"{rest.name}: WebSocket route emitted as REST")
    return "ChatStreamInput.message: ClientMessage; ServerFrame.message: ServerMessage"


def verify(language, name, model, generated):
    shapes = json.loads(model.read_bytes())["shapes"]
    root = generated / "src/generated/example"
    if name.startswith("sql-"):
        return sql(shapes, root)
    if name.endswith("-websocket-api"):
        return frames(language, shapes, root)
    if name in REDIRECTS:
        service, group, uri = REDIRECTS[name]
        require(
            root / service / f"apis/{group}_api.py",
            f'@router.get( "{uri}", responses={{ 200:',
        )
        require(
            root / service / "operation_bindings.py",
            'ResponseVariantBinding( "Redirect", 200, None, header_bindings=(("url", "Location"),), )',
        )
        return f"GET {uri}: 200 with Location"
    if name == "http-fastapi-httpx-combined-api":
        packages = shapes["example#Packages"]["traits"]
        if (
            "smithy.api#uniqueItems" in packages
            or packages["smithy.api#length"]["min"] != 1
        ):
            raise ValueError("expected nonempty Packages without uniqueness")
        require(root / "package_details.py", "weightKg: float")
        require(
            root / "item_details.py",
            "Field(min_length=1, max_length=3), _validation.unique_items",
        )
        return "Packages keeps Float and minimum length; Labels stays unique"
    member = shapes["example#TimestampList"]["member"]
    if member["traits"]["smithy.api#timestampFormat"] != "http-date":
        raise ValueError("expected http-date on TimestampList$member")
    require(
        root / "warehouse_api/client/warehouse_sync_client.py",
        'for value in windows: query_params.append(("window", '
        '_serialize_query_value(value, timestamp_format="http-date")))',
        '("if-modified-since", _serialize_query_value(modified_since, timestamp_format="http-date"))',
    )
    return "http-date on TimestampList$member and each window query value"
