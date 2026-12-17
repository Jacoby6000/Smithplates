$version: "2.0"

namespace example

use smithplates.codegen.http#httpService
use smithplates.codegen.http#modelPolicy
use smithplates.codegen.http#websocket
use smithy.api#http
use smithy.api#httpLabel
use smithy.api#tags
use smithy.api#readonly

@httpService
service ChatApi {
    version: "1"
    operations: [ListRooms, ChatStream, SendRoomMessage, WatchChannel]
}

@tags(["rooms"])
@http(method: "GET", uri: "/rooms", code: 200)
@readonly
operation ListRooms {
    output: RoomListOutput
}

@tags(["rooms"])
@http(method: "GET", uri: "/chat", code: 200)
@websocket
operation ChatStream {
    input: ClientMessage
    output: ServerMessage
}

@tags(["rooms"])
@http(method: "GET", uri: "/rooms/{roomId}/send", code: 200)
@websocket
operation SendRoomMessage {
    input: SendRoomMessageInput
    output: ServerMessage
}

@modelPolicy(unknownFields: "allow")
structure SendRoomMessageInput {
    @required
    @httpLabel
    @pattern("^[a-z]+$")
    roomId: String

    @required
    @length(min: 1)
    text: String

    id: String
    sentBy: String
    @jsonName("reply-to")
    @length(min: 1)
    reply_to: String
    @jsonName("a\rb\u0000c")
    escaped: String

    count: Integer = 5
    tags: StringList = []
    @required priority: Priority = 1
    amount: Money = 1.25

    metadata: Room
    slots: Slots
    source: _InputSlot
    at: EventTime
    times: EventTimes
    @timestampFormat("epoch-seconds")
    epoch: Timestamp
    detail: TypeAdapter
}

timestamp EventTime
list EventTimes { member: EventTime }
structure TypeAdapter { @required count: Integer }

@sparse
list Slots {
    member: Slot
}

structure Slot {
    @required count: Integer
}

structure _InputSlot {
    @required from: String
}

intEnum Priority {
    LOW = 1
    HIGH = 2
}

bigDecimal Money

@tags(["rooms"])
@http(method: "GET", uri: "/channels/{channel}", code: 200)
@websocket
operation WatchChannel {
    input := {
        @required
        @httpLabel
        @range(min: 1)
        channel: Integer
    }
    output: ServerMessage
}

@uniqueItems
list StringList {
    member: String
}

structure Room {
    @required
    roomId: String

    @required
    name: String
}

list RoomList {
    member: Room
}

structure RoomListOutput {
    @required
    rooms: RoomList
}

union ClientMessage {
    join: JoinRoom
    leave: LeaveRoom
    @jsonName("ping-request")
    Ping: Ping
}

structure JoinRoom {
    @required
    roomId: String

    @jsonName("room-priority")
    Priority: Priority = 1
}

structure LeaveRoom {
    @required
    roomId: String
}

structure Ping {
    @required
    @length(min: 1)
    @jsonName("request-id")
    nonce: String
}

union ServerMessage {
    welcome: Welcome
    roomJoined: RoomJoined
    @jsonName("ping-response")
    pong: Pong
    error: ServerError
}

structure Welcome {
    @required
    message: String
}

structure RoomJoined {
    @required
    roomId: String
}

structure Pong {
    @required
    nonce: String
}

structure ServerError {
    @required
    detail: String
}
