# Exchange messages over WebSockets

Model a socket operation, register its FastAPI handler and check a
round trip with a generated Python or TypeScript client. Use the normal
[HTTP settings](../http-plugin.md#configuration). REST routers and client
methods **skip** socket operations. Only FastAPI generates a socket server.

## Model the endpoint

This `model/chat.smithy` defines an anonymous echo service. `@http` sets
the upgrade path; `@tags` supplies the required route group. The suppression
covers Smithy's GET message-body check.

```smithy
$version: "2.0"
namespace example

use smithplates.codegen.http#httpService
use smithplates.codegen.http#websocket

@httpService
service ChatApi {
    version: "1"
    operations: [ChatStream]
}

@suppress(["HttpMethodSemantics"])
@tags(["chat"])
@http(method: "GET", uri: "/chat", code: 200)
@readonly
@websocket
operation ChatStream {
    input: ClientMessage
    output: ServerMessage
}

structure ClientMessage { @required text: String }
structure ServerMessage { @required reply: String }
```

Input describes messages **to** the server, output messages **to** the
client. Declare at least one direction. With Java Smithy, use structures
for operation input and output; nest a union or optional members for
different message kinds. Keep operation names and Python aliases unique
across REST and sockets. For `/streams/{streamId}/events`, bind `streamId`
with `@required @httpLabel`. Pass it when connecting, not in each frame.

[Regenerate](../rust-run.md) with `ChatApi` selected. Look for
`example/chat_api/websocket_routes.py` and `example/chat_api/client/websocket_client.py`
under the generated Python package. The client stays async even in
`sync` REST mode.

## Register the FastAPI handler

Implement `WebsocketHandlers` from `websocket_routes.py`. Include the
router once during app construction, separately from REST.

**Fragment — existing FastAPI `app`**, with the default `generated` root:

```python
from fastapi import WebSocket
from generated.example.chat_api.websocket_routes import build_websocket_router
from generated.example.client_message import ClientMessage
from generated.example.server_message import ServerMessage


class Chat:
    async def handle_chat_stream(self, websocket: WebSocket, message: ClientMessage) -> None:
        reply = ServerMessage(reply=message.text)
        await websocket.send_text(reply.model_dump_json(by_alias=True))


app.include_router(build_websocket_router(Chat()))
```

The router accepts the socket and calls your handler for each validated
input message. Without message input, it calls your handler once with the
socket and any labels. Send replies on the live `WebSocket`; generated
`send_<operation>_message` functions are local to the router factory,
not module imports.

### Bind frame keys

When labels share an input with message members, use the generated
`TypedDict` keys. Python `id_` and `sent_by` map to JSON `id` and
`sentBy`. `@jsonName("sent-by")` overrides `sentBy`. With
`extra_fields: "allow"`, extra frame keys that would overwrite Python
members are rejected even without the corresponding wire key.

Nested structures and union variants honor `@jsonName` too: for
`@jsonName("ping-request") Ping: Ping`, the JSON key is `ping-request`
and the Python attribute is `.Ping`. Pass wire keys to `model_validate`
and serialize manually with `model_dump(mode="json", by_alias=True)`.

## Python handshake authentication

For a protected socket, declare `@httpBearerAuth` on the service.
If it has other schemes, select only `@auth([httpBearerAuth])` on the
operation. Other handshake schemes and authenticated TypeScript sockets
fail generation.

| Selection | Opening handshake | Handler |
| --- | --- | --- |
| Required bearer | One valid `Authorization: Bearer …` | `auth: AuthContext` |
| Bearer with `@optionalAuth` | Valid header or no header | `auth: AuthContext \| None` |
| `@auth([])` | No provider or verifier call | No auth parameter |

Configure the same [FastAPI verifier](authentication.md#verify-callers-on-fastapi)
as for REST. The router verifies once before acceptance, then reuses the
context for handler calls. A bad or duplicate credential causes a
pre-accept close (HTTP 403), even on optional auth. The `{auth}` label
becomes `auth_label` with underscores added as necessary. You enforce
resource permissions and session revocation.

Pass `auth_provider=` to the Python socket client. It resolves credentials
on each connection attempt and fails before I/O if required auth is
unavailable. Use `wss://` remotely. Sending credentials requires
`websockets>=17.4` so cross-origin redirects strip `Authorization`.
Anonymous connections can use `websockets>=15`.

## Check the exchange

**Fragment — async Python caller.** Pass the running echo server's base
WebSocket URL to `check_chat`, without `/chat`.

```python
from generated.example.chat_api.client.websocket_client import ChatApiWebsocketClient
from generated.example.client_message import ClientMessage


async def check_chat(socket_url: str) -> None:
    client = ChatApiWebsocketClient(base_url=socket_url)
    async with await client.connect_chat_stream() as conn:
        await conn.send(ClientMessage(text="hello"))
        assert (await conn.receive()).reply == "hello"
```

Expect `{"text":"hello"}` outbound and `{"reply":"hello"}` inbound on
`/chat`. For multiple replies use `async for message in conn`. Outside a
context manager, call `await conn.close()`. Invalid JSON or a failed
[request check](../http-plugin.md#python-request-validation) after acceptance
closes the socket with code 1008 and no reason.

For an anonymous [TypeScript client](../typescript.md), `connectChatStream()`
returns immediately and doesn't expose the browser's `open` event. To send
the first message, open a native socket and wrap it in the generated
connection. Pass the full URL, including `/chat`, to `checkChat`:

```ts
import { ChatStreamConnection } from "generated/example/chatApi/clients/websocketClient";

export function checkChat(url: string) {
  const socket = new WebSocket(url);
  socket.addEventListener("error", console.error);
  socket.addEventListener("open", () => {
    const chat = new ChatStreamConnection(socket);
    chat.onMessage(({ reply }) => {
      chat.close();
      console.assert(reply === "hello", reply);
    });
    chat.send({ text: "hello" });
  });
}
```

`onMessage`, `onClose` and `onError` each return an unsubscribe function.
`onError` receives the native browser `Event`. Your application decides
when to reconnect.

## Tracing and OpenAPI

For tracing, distinguish [upgrade and message context](../python-opentelemetry.md#websockets).
`smithplates --openapi` preserves `@websocket`. Filter socket operations
before [OpenAPI staging](../openapi.md) if they shouldn't appear.

See the [Python Petstore](../../../example/python/src/server/) for a
server that registers both REST groups and `PetEventsHandlers`.
