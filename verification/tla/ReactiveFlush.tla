---- MODULE ReactiveFlush ----
EXTENDS Integers, FiniteSets, Sequences, TLC

CONSTANTS
    Values,
    RecoversFromPanic,
    SkipsRemoved,
    MaxOperations,
    Tracing

Effects == 1..3
Behaviors == {"reads", "panics", "removes", "copies"}
PanicValue == 1
RemoveValue == 2
Half(value) == value \div 2
NextEffect(e) == (e % 3) + 1

VARIABLES
    source, half, copy,
    behavior, live, seen, failed,
    pending, notify, ready,
    phase, operations, trace

state == <<source, half, copy, behavior, live, seen, failed,
           pending, notify, ready, phase, operations>>
vars == <<state, trace>>

Current == <<source, half, copy>>
Min(set) == CHOOSE x \in set : \A y \in set : x <= y

Init ==
    /\ source = 0
    /\ half = 0
    /\ copy = 0
    /\ behavior \in [Effects -> Behaviors]
    /\ live = Effects
    /\ seen = [e \in Effects |-> <<0, 0, 0>>]
    /\ failed = {}
    /\ pending = {}
    /\ notify = {}
    /\ ready = {}
    /\ phase = "idle"
    /\ operations = 0
    /\ trace = <<>>

Show(triple) ==
    ToString(triple[1]) \o "," \o ToString(triple[2]) \o "," \o ToString(triple[3])

Note(text) == trace' = IF Tracing THEN Append(trace, text) ELSE trace

NoteSettled(panicked) ==
    Note("settled " \o ToString(panicked) \o " " \o Show(<<source, half', copy'>>)
         \o " " \o Show(seen'[1]) \o " " \o Show(seen'[2]) \o " " \o Show(seen'[3]))

CanOperate == phase = "idle" /\ operations < MaxOperations

SetSource(value) ==
    /\ CanOperate
    /\ value # source
    /\ source' = value
    /\ pending' = pending \union {"source"}
    /\ notify' = notify \union {"source"}
    /\ phase' = "internal"
    /\ operations' = operations + 1
    /\ UNCHANGED <<half, copy, behavior, live, seen, failed, ready>>
    /\ Note("set " \o ToString(value))

EmptyBatch ==
    /\ CanOperate
    /\ phase' = "internal"
    /\ operations' = operations + 1
    /\ UNCHANGED <<source, half, copy, behavior, live, seen, failed,
                   pending, notify, ready>>
    /\ Note("batch 0")

Unsubscribe(e) ==
    /\ CanOperate
    /\ e \in live
    /\ live' = live \ {e}
    /\ operations' = operations + 1
    /\ UNCHANGED <<source, half, copy, behavior, seen, failed,
                   pending, notify, ready, phase>>
    /\ Note("unsubscribe " \o ToString(e))

Propagate ==
    /\ phase = "internal"
    /\ pending # {}
    /\ half' = IF "source" \in pending THEN Half(source) ELSE half
    /\ pending' = IF half' # half THEN {"half"} ELSE {}
    /\ notify' = notify \union pending'
    /\ UNCHANGED <<source, copy, behavior, live, seen, failed,
                   ready, phase, operations, trace>>

Collect ==
    /\ phase = "internal"
    /\ pending = {}
    /\ ready' = IF notify = {} THEN ready ELSE ready \union live
    /\ notify' = {}
    /\ phase' = "observers"
    /\ UNCHANGED <<source, half, copy, behavior, live, seen, failed,
                   pending, operations, trace>>

Panics(e) == behavior[e] = "panics" /\ source = PanicValue
Removes(e) == behavior[e] = "removes" /\ source = RemoveValue
Copies(e) == behavior[e] = "copies" /\ copy # source

Skip ==
    /\ phase = "observers"
    /\ ready # {}
    /\ SkipsRemoved
    /\ Min(ready) \notin live
    /\ ready' = ready \ {Min(ready)}
    /\ UNCHANGED <<source, half, copy, behavior, live, seen, failed,
                   pending, notify, phase, operations, trace>>

Run ==
    /\ phase = "observers"
    /\ ready # {}
    /\ SkipsRemoved => Min(ready) \in live
    /\ LET e == Min(ready) IN
        /\ ready' = ready \ {e}
        /\ IF Panics(e)
           THEN /\ failed' = failed \union {e}
                /\ phase' = IF RecoversFromPanic THEN "idle" ELSE "stuck"
                /\ UNCHANGED <<half, copy, live, seen, pending, notify>>
                /\ NoteSettled(TRUE)
           ELSE /\ failed' = failed \ {e}
                /\ seen' = [seen EXCEPT ![e] = Current]
                /\ live' = IF Removes(e) THEN live \ {NextEffect(e)} ELSE live
                /\ copy' = IF Copies(e) THEN source ELSE copy
                /\ pending' = IF Copies(e) THEN pending \union {"copy"} ELSE pending
                /\ notify' = IF Copies(e) THEN notify \union {"copy"} ELSE notify
                /\ UNCHANGED <<half, phase, trace>>
    /\ UNCHANGED <<source, behavior, operations>>

Finish ==
    /\ phase = "observers"
    /\ ready = {}
    /\ phase' = IF pending = {} THEN "idle" ELSE "internal"
    /\ UNCHANGED <<source, half, copy, behavior, live, seen, failed,
                   pending, notify, ready, operations>>
    /\ IF pending = {} THEN NoteSettled(FALSE) ELSE UNCHANGED trace

Operate ==
    \/ EmptyBatch
    \/ \E value \in Values : SetSource(value)
    \/ \E e \in Effects : Unsubscribe(e)

Flush == Propagate \/ Collect \/ Skip \/ Run \/ Finish

Next == Operate \/ Flush

Spec == Init /\ [][Next]_vars /\ WF_vars(Flush)

UpToDate(e) == seen[e] = Current

NoUpdateIsLost ==
    phase = "idle" =>
        \A e \in live :
            UpToDate(e) \/ e \in ready \/ e \in failed \/ notify # {}

WorkWaitsOnlyAfterAPanic ==
    (phase = "idle" /\ failed = {}) => ready \intersect live = {} /\ notify = {}

NoEffectSeesAStaleComputedValue ==
    \A e \in Effects : seen[e][2] = Half(seen[e][1])

RemovedEffectsNeverRun ==
    [][\A e \in Effects \ live : seen'[e] = seen[e]]_vars

EveryFlushEnds == (phase # "idle") ~> (phase = "idle")

RECURSIVE Join(_)
Join(steps) == IF steps = <<>> THEN "" ELSE Head(steps) \o ";" \o Join(Tail(steps))
PrintTrace ==
    (phase = "idle" /\ operations = MaxOperations) =>
        PrintT("TRACE " \o behavior[1] \o " " \o behavior[2] \o " " \o behavior[3]
               \o ";" \o Join(trace))
====
