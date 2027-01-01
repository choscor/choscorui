---- MODULE FramePacing ----
EXTENDS Integers, FiniteSets, Sequences, TLC

CONSTANTS
    Addresses,
    MaxRequests,
    MaxLost,
    MaxToggles,
    MaxLate,
    CountsSeparately,
    TraceLength

InFlightLimit == 2
Drawables == 3
None == 0
Waiting == 1

VARIABLES
    pending, visible, linkRunning, wanted, committed, stale,
    submitted, held, waiting, tally,
    requests, lost, toggles, late, trace

state == <<pending, visible, linkRunning, wanted, committed, stale,
           submitted, held, waiting, tally, requests, lost, toggles, late>>
vars == <<state, trace>>

Entries(table) == {a \in Addresses : table[a] # None}
Unpresented(table, count) ==
    IF CountsSeparately THEN count ELSE Cardinality(Entries(table))
FreeAddresses ==
    LET free == Addresses \ held IN
    IF TraceLength = 0 THEN free
    ELSE {a \in free : \A b \in free : a <= b}

Init ==
    /\ pending = TRUE
    /\ visible = FALSE
    /\ linkRunning = FALSE
    /\ wanted = 1
    /\ committed = 0
    /\ stale = FALSE
    /\ submitted = {}
    /\ held = {}
    /\ waiting = [a \in Addresses |-> None]
    /\ tally = 0
    /\ requests = 0
    /\ lost = 0
    /\ toggles = 0
    /\ late = 0
    /\ trace = <<>>

Record(action, address) ==
    trace' = IF TraceLength = 0 THEN trace ELSE
        Append(trace,
            action \o " " \o ToString(address)
            \o " " \o ToString(pending')
            \o " " \o ToString(linkRunning')
            \o " " \o ToString(Cardinality(submitted'))
            \o " " \o ToString(Unpresented(waiting', tally'))
            \o " " \o ToString(committed'))

Drive(isPending, isVisible, want, action) ==
    LET before == Unpresented(waiting, tally)
        stalled == isVisible /\ submitted = {} /\ before > 0 /\ stale
        table == IF stalled THEN [a \in Addresses |-> None] ELSE waiting
        count == IF stalled THEN tally - Cardinality(Entries(waiting)) ELSE tally
        due == (isPending \/ stalled) /\ isVisible
        mayRender == /\ due
                     /\ Cardinality(submitted) < InFlightLimit
                     /\ Unpresented(table, count) < Drawables
                     /\ Cardinality(held) < Drawables
    IN  /\ wanted' = want
        /\ visible' = isVisible
        /\ IF mayRender
           THEN \E a \in FreeAddresses :
                LET next == [table EXCEPT ![a] = Waiting] IN
                /\ pending' = FALSE
                /\ committed' = want
                /\ stale' = FALSE
                /\ submitted' = submitted \union {a}
                /\ held' = held \union {a}
                /\ waiting' = next
                /\ tally' = count + 1
                /\ linkRunning' = TRUE
                /\ Record(action, a)
           ELSE /\ pending' = (isPending \/ stalled)
                /\ waiting' = table
                /\ tally' = count
                /\ linkRunning' = (due \/ Unpresented(table, count) > 0)
                /\ UNCHANGED <<committed, stale, submitted, held>>
                /\ Record(action, 0)

Request ==
    /\ requests < MaxRequests
    /\ requests' = requests + 1
    /\ UNCHANGED <<lost, toggles, late>>
    /\ Drive(TRUE, visible, wanted + 1, "request")

Refresh ==
    /\ linkRunning
    /\ visible
    /\ UNCHANGED <<requests, lost, toggles, late>>
    /\ Drive(pending, visible, wanted, "refresh")

Show ==
    /\ ~visible
    /\ UNCHANGED <<requests, lost, toggles, late>>
    /\ Drive(pending, TRUE, wanted, "show")

Hide ==
    /\ visible
    /\ toggles < MaxToggles
    /\ toggles' = toggles + 1
    /\ UNCHANGED <<requests, lost, late>>
    /\ Drive(pending, FALSE, wanted, "hide")

Complete(a) ==
    /\ a \in submitted
    /\ submitted' = submitted \ {a}
    /\ UNCHANGED <<pending, visible, linkRunning, wanted, committed, stale,
                   held, waiting, tally, requests, lost, toggles, late>>
    /\ Record("complete", a)

Present(a) ==
    /\ a \in held
    /\ a \notin submitted
    /\ held' = held \ {a}
    /\ waiting' = [waiting EXCEPT ![a] = None]
    /\ tally' = IF waiting[a] # None THEN tally - 1 ELSE tally
    /\ UNCHANGED <<pending, visible, linkRunning, wanted, committed, stale,
                   submitted, requests, lost, toggles, late>>
    /\ Record("present", a)

LoseHandler(a) ==
    /\ a \in held
    /\ a \notin submitted
    /\ lost < MaxLost
    /\ lost' = lost + 1
    /\ held' = held \ {a}
    /\ UNCHANGED <<pending, visible, linkRunning, wanted, committed, stale,
                   submitted, waiting, tally, requests, toggles, late>>
    /\ Record("lose", a)

Stall ==
    /\ ~stale
    /\ committed > 0
    /\ held = {} \/ late < MaxLate
    /\ late' = IF held = {} THEN late ELSE late + 1
    /\ stale' = TRUE
    /\ UNCHANGED <<pending, visible, linkRunning, wanted, committed,
                   submitted, held, waiting, tally, requests, lost, toggles>>
    /\ Record("stall", 0)

Next ==
    /\ TraceLength = 0 \/ Len(trace) < TraceLength
    /\ \/ Request \/ Refresh \/ Show \/ Hide \/ Stall
       \/ \E a \in Addresses : Complete(a) \/ Present(a) \/ LoseHandler(a)

Fairness ==
    /\ WF_vars(Refresh)
    /\ WF_vars(Show)
    /\ WF_vars(Stall)
    /\ \A a \in Addresses :
        /\ WF_vars(Complete(a))
        /\ WF_vars(Present(a) \/ LoseHandler(a))

Spec == Init /\ [][Next]_vars /\ Fairness

InFlightIsBounded == Cardinality(submitted) <= InFlightLimit
AWaitingFrameHasARunningLink == (pending /\ visible) => linkRunning
NothingIsForgotten == (~pending) => committed = wanted

BecomesIdle == <>[](~linkRunning)
ShowsTheNewestContent == <>[](committed = wanted)

RECURSIVE Join(_)
Join(steps) == IF steps = <<>> THEN "" ELSE Head(steps) \o ";" \o Join(Tail(steps))
PrintTrace == (Len(trace) = TraceLength) => PrintT("TRACE " \o Join(trace))
====
