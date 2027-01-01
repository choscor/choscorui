use crate::harness::run;

#[test]
fn a_stack_shows_the_last_screen_and_goes_back_through_the_same_state() {
    let mut app = run(r#"
return App(function()
	local path = ui.state({} :: { string })
	local function open(name)
		return function()
			path:update(function(list) table.insert(list, name) end)
		end
	end
	return VStack({
		Text(function() return `at {table.concat(path.value, "/")}` end),
		ui.NavigationStack(path, {
			title = "Library",
			content = function() return Button("Open", open("Book")) end,
		}, function(route)
			return {
				title = route,
				content = function()
					return VStack({ Text(`page of {route}`), Button("Deeper", open("Notes")) })
				end,
				actions = function() return Button("Star", print) end,
			}
		end),
	})
end)"#);
    app.press("Open");
    assert!(app.texts().contains(&"page of Book".to_owned()));
    app.node("Star");
    assert_eq!(app.host().find("Open"), None);
    app.press("Deeper");
    assert_eq!(app.texts()[0], "at Book/Notes");
    app.press("Book");
    assert_eq!(app.texts()[0], "at Book");
    app.press("Library");
    assert_eq!(app.texts()[0], "at ");
    app.node("Open");
    app.assert_clean();
}

#[test]
fn a_wrong_screen_is_named_and_the_rest_of_the_app_continues() {
    let mut app = run(r#"
return App(function()
	local path = ui.state({ "a" })
	return VStack({
		Text("still here"),
		ui.NavigationStack(path, { title = "Root", content = print }, function(route)
			return Text(route)
		end),
	})
end)"#);
    assert_eq!(app.texts()[0], "still here");
    let errors = app.errors();
    assert!(
        errors
            .iter()
            .any(|error| error.contains("expected a screen") && error.contains("got a view")),
        "{errors:?}"
    );
}
