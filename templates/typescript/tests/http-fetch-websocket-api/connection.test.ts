import assert from "node:assert/strict";
import test, { type TestContext } from "node:test";

import { ChatApiWebsocketClient } from "generated/example/chatApi/clients/websocketClient";

function captureSockets(t: TestContext) {
  const sockets: FakeSocket[] = [];
  class FakeSocket extends EventTarget {
    readonly sent: string[] = [];
    closed = false;

    constructor(readonly url: string) {
      super();
      sockets.push(this);
    }

    send(value: string) {
      this.sent.push(value);
    }

    close() {
      this.closed = true;
    }
  }

  const original = Object.getOwnPropertyDescriptor(globalThis, "WebSocket");
  Object.defineProperty(globalThis, "WebSocket", { configurable: true, value: FakeSocket });
  t.after(() => {
    if (original) {
      Object.defineProperty(globalThis, "WebSocket", original);
    } else {
      Reflect.deleteProperty(globalThis, "WebSocket");
    }
  });
  return sockets;
}

test("chat sends union messages and decodes text and binary frames until unsubscribed", (t) => {
  const sockets = captureSockets(t);
  const chat = new ChatApiWebsocketClient("wss://socket.example///").connectChatStream();
  const [socket] = sockets;
  assert.equal(socket.url, "wss://socket.example/chat");
  chat.send({ ping: { nonce: "a" } });
  assert.deepEqual(socket.sent, ['{"ping":{"nonce":"a"}}']);

  const messages: unknown[] = [];
  const stop = chat.onMessage((message) => messages.push(message));
  const pong = { pong: { nonce: "a" } };
  const data = JSON.stringify(pong);
  socket.dispatchEvent(new MessageEvent("message", { data }));
  socket.dispatchEvent(new MessageEvent("message", { data: new TextEncoder().encode(data) }));
  stop();
  socket.dispatchEvent(new MessageEvent("message", { data }));
  assert.deepEqual(messages, [pong, pong]);

  chat.close();
  assert.equal(socket.closed, true);
});

test("room connections encode labels, omit them from messages and keep watches receive-only", (t) => {
  const sockets = captureSockets(t);
  const client = new ChatApiWebsocketClient("wss://socket.example");
  const sender = client.connectSendRoomMessage("room/1!");
  const watcher = client.connectWatchRoom("a b");
  const [sendSocket, watchSocket] = sockets;
  assert.equal(sendSocket.url, "wss://socket.example/rooms/room%2F1%21/send");
  assert.equal(watchSocket.url, "wss://socket.example/rooms/a%20b/watch");
  sender.send({ text: "hello", tags: ["x"] });
  assert.deepEqual(sendSocket.sent, ['{"text":"hello","tags":["x"]}']);
  assert.equal("send" in watcher, false);

  const onError = t.mock.fn();
  const stop = watcher.onError(onError);
  watchSocket.dispatchEvent(new Event("error"));
  stop();
  watchSocket.dispatchEvent(new Event("error"));
  assert.equal(onError.mock.callCount(), 1);
});
