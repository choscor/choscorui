use crate::harness::run;
use choscorui::core::SemanticRole;

const TODOS: &str = r#"
return App(function()
	local built = ui.state(0)
	local only = ui.state(false)
	local todos = ui.state({
		{ id = 1, title = "one", done = false },
		{ id = 2, title = "two", done = true },
		{ id = 3, title = "three", done = false },
	})
	return VStack({
		Button("First", function()
			todos:update(function(list) table.insert(list, 1, { id = 9, title = "zero", done = false }) end)
		end),
		Button("Drop", function()
			todos:update(function(list) table.remove(list, 1) end)
		end),
		Button("Filter", function() only.value = true end),
		ui.ForEach(todos, function(todo)
			built.value = built:peek() + 1
			return HStack({
				ui.Checkbox(function() return todo.value.title end, todo:field("done")),
				Button(`Rename {todo:peek().id}`, function()
					todos:update(function(list) list[1] = list[1] end)
					todo.value = { id = todo.value.id, title = todo.value.title .. "!", done = todo.value.done }
				end),
			})
		end, { where = function(todo) return not only.value or not todo.done end }),
		Text(function()
			local done = {}
			for _, todo in todos.value do table.insert(done, `{todo.title}={todo.done}`) end
			return table.concat(done, " ")
		end),
		Text(function() return `built {built.value}` end),
	})
end, { height = 900 })"#;

#[test]
fn a_row_edits_its_own_item_and_only_new_rows_are_built() {
    let mut app = run(TODOS);
    app.press("one");
    assert_eq!(app.texts(), ["one=true two=true three=false", "built 3"]);
    app.press("First");
    app.press("three");
    assert_eq!(
        app.texts(),
        ["zero=false one=true two=true three=true", "built 4"]
    );
    app.press("Rename 2");
    assert_eq!(
        app.texts(),
        ["zero=false one=true two!=true three=true", "built 4"]
    );
    app.press("Drop");
    app.press("two!");
    assert_eq!(app.texts(), ["one=true two!=false three=true", "built 4"]);
    app.assert_clean();
}

#[test]
fn a_filtered_list_still_edits_the_original() {
    let mut app = run(TODOS);
    app.press("Filter");
    assert!(app.host().find("two").is_none());
    app.press("three");
    assert!(app.host().find("three").is_none());
    assert_eq!(app.texts()[0], "one=false two=true three=true");
    app.assert_clean();
}

#[test]
fn a_long_list_builds_only_the_rows_on_screen() {
    let mut app = run(r#"
local built = 0
return App(function()
	local items = {}
	for index = 1, 10000 do items[index] = { id = index, title = `row {index}` } end
	local rows, shown = ui.state(items), ui.state("")
	return VStack({ alignment = "fill",
		Button("Count", function() shown.value = tostring(built) end),
		Button("Reverse", function()
			rows:update(function(list)
				for left = 1, #list // 2 do
					list[left], list[#list + 1 - left] = list[#list + 1 - left], list[left]
				end
			end)
		end),
		ui.List(rows, function(row)
			built += 1
			return Text(function() return row.value.title end)
		end, { rowHeight = 20 }):grow(),
		Text(function() return shown.value end):accessibilityLabel("built"),
	})
end, { width = 300, height = 300 })"#);
    let rows = |app: &mut crate::harness::Running| -> Vec<String> {
        let texts = app.texts();
        texts
            .into_iter()
            .filter(|t| t.starts_with("row "))
            .collect()
    };
    let first = rows(&mut app);
    assert!((5..40).contains(&first.len()), "{}", first.len());
    assert_eq!(first[0], "row 1");
    app.press("Reverse");
    assert_eq!(rows(&mut app)[0], "row 10000");
    app.assert_clean();
}

#[test]
fn duplicate_and_missing_ids_are_named() {
    let duplicate = run(r#"
return App(function()
	return ui.ForEach({ { id = 4 }, { id = 4 } }, function() return Text("x") end)
end)"#);
    assert!(duplicate.errors()[0].contains("items 1 and 2 have the same id 4"));
    let missing = run(r#"
return App(function()
	return ui.ForEach({ { name = "a" } }, function() return Text("x") end)
end)"#);
    assert!(missing.errors()[0].contains("item 1 has no id"));
}

#[test]
fn plain_lists_of_text_work_without_ids() {
    let mut app = run(r#"
return App(function()
	return ui.ForEach({ "a", "b" }, function(name) return Text(name) end)
end)"#);
    assert_eq!(app.texts(), ["a", "b"]);
    let (snapshot, _) = app.host().semantics();
    assert!(
        snapshot
            .iter()
            .filter(|entry| entry.node.name != "Notifications")
            .all(|entry| entry.node.role == SemanticRole::StaticText)
    );
    app.assert_clean();
}
