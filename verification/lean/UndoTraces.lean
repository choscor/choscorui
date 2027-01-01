import UndoHistory

open UndoHistory

def names : List (Char × (Nat → Operation Nat)) := [
  ('p', .push), ('m', .pushMerging), ('k', fun _ => .breakMerge), ('b', fun _ => .beginGroup),
  ('e', fun _ => .endGroup), ('u', fun _ => .undo), ('r', fun _ => .redo),
  ('s', fun _ => .setClean), ('c', fun _ => .clear)]

def observe (w : World Nat) : String :=
  let s := w.stack
  let document := ",".intercalate (w.document.map toString)
  s!"{s.isClean} {s.canUndo} {s.canRedo} {s.groups.length} {s.applied} [{document}]"

partial def explore (out : IO.FS.Stream) (depth : Nat) (path : String) (w : World Nat) : IO Unit := do
  if !path.isEmpty then out.putStrLn s!"{w.stack.limit} {path} {observe w}"
  if depth > 0 then
    for (name, operation) in names do
      explore out (depth - 1) (path.push name) (step w (operation path.length))

def main (arguments : List String) : IO Unit := do
  let depth := (arguments.head?.bind String.toNat?).getD 4
  let out ← IO.getStdout
  for limit in [1, 2, 3] do
    explore out depth "" (start limit)
