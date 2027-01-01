local datetime = require("@choscorui/datetime")
local desktop = require("@choscorui/desktop")
local errors = require("@choscorui/errors")
local github = require("./github")
local log = require("@choscorui/log")
local store = require("./store")
local task = require("@choscorui/task")
local theme = require("./theme")
local ui = require("@choscorui/ui")

type Repository = github.Repository

local REFRESH_SECONDS = 600

local function ago(moment: number): string
	local past, now = datetime.fromTimestamp(moment), datetime.now()
	for _, unit in { "year", "month", "day", "hour", "minute" } :: { datetime.Unit } do
		local count = datetime.count(past, now, unit)
		if count > 0 then
			return `{count} {unit}{if count == 1 then "" else "s"} ago`
		end
	end
	return "just now"
end

local function Card(repository: ui.Row<Repository>, busy: ui.State<boolean>, remove: () -> ()): ui.View
	return ui.VStack({
		spacing = 6,
		alignment = "fill",
		ui.HStack({
			spacing = 8,
			ui.Text(function()
				return repository.value.id
			end):font("headline"),
			ui.Spacer(),
			ui.Button("Open", function()
				desktop.open(`https://github.com/{repository:peek().id}`)
			end)
				:style("quiet")
				:accessibilityLabel(`Open {repository:peek().id}`),
			ui.Button("Remove", remove)
				:style("quiet")
				:disabled(busy)
				:accessibilityLabel(`Remove {repository:peek().id}`),
		}),
		ui.Show(function()
			return repository.value.about ~= ""
		end, function()
			return ui.Text(function()
				return repository.value.about
			end)
		end),
		ui.Text(function()
			local now = repository.value
			return `{now.stars} stars, {now.issues} open issues, pushed {ago(now.pushed)}`
		end):font("footnote"):foreground("muted"),
		ui.Show(function()
			return repository.value.problem ~= nil
		end, function()
			return ui.Text(function()
				return repository.value.problem or ""
			end):font("footnote"):foreground("danger")
		end),
	}):padding(14):background("card"):border("line"):radius(10)
end

local function Repositories(): ui.View
	local repositories = ui.state({} :: { Repository })
	local draft = ui.state("")
	local problem = ui.state("")
	local busy = ui.state(false)

	local function attempt(work: () -> ())
		problem.value = ""
		busy.value = true
		local ok, caught = pcall(work)
		busy.value = false
		if not ok then
			local failure = errors.from(caught)
			log.warn(failure.message, { kind = failure.kind })
			problem.value = failure.message
		end
	end

	local function change(edit: (list: { Repository }) -> ())
		repositories:update(edit)
		store.save(repositories:peek())
	end

	local function replace(fresh: Repository)
		repositories:update(function(list)
			for index, known in list do
				if known.id == fresh.id then
					list[index] = fresh
				end
			end
		end)
	end

	local function add()
		local name = github.name(draft:peek())
		if not name then
			problem.value = "Write a repository as owner/name"
			return
		end
		attempt(function()
			local fresh = github.fetch(name)
			for _, known in repositories:peek() do
				if known.id == fresh.id then
					error(errors.new("alreadyExists", `{fresh.id} is in the list`), 0)
				end
			end
			change(function(list)
				table.insert(list, fresh)
			end)
			draft.value = ""
		end)
	end

	local function refresh()
		attempt(function()
			local works = {}
			for _, known in repositories:peek() do
				table.insert(works, function()
					local ok, result = pcall(github.fetch, known.id)
					if ok then
						replace(result)
					else
						local stale = table.clone(known)
						stale.problem = errors.from(result).message
						replace(stale)
					end
					return ok
				end)
			end
			task.all(works)
			store.save(repositories:peek())
		end)
	end

	ui.task(function()
		attempt(function()
			repositories.value = store.load()
		end)
		while true do
			if #repositories:peek() > 0 then
				refresh()
			end
			task.sleep(REFRESH_SECONDS)
		end
	end)

	return ui.VStack({
		spacing = 14,
		alignment = "fill",
		ui.HStack({
			spacing = 8,
			ui.TextField("Repository", draft, { placeholder = "owner/name" }):onSubmit(add):disabled(busy):grow("horizontal"),
			ui.Button("Add", add):style("main"):disabled(busy),
			ui.Button("Refresh", refresh):disabled(busy),
		}),
		ui.Show(function()
			return problem.value ~= ""
		end, function()
			return ui.Text(problem):foreground("danger")
		end),
		ui.Show(function()
			return #repositories.value == 0 and not busy.value
		end, function()
			return ui.Text("Add a GitHub repository to follow it."):foreground("muted")
		end),
		ui.ScrollView({
			ui.VStack({
				spacing = 10,
				alignment = "fill",
				ui.ForEach(repositories, function(repository)
					return Card(repository, busy, function()
						local id = repository:peek().id
						attempt(function()
							change(function(list)
								for index, known in list do
									if known.id == id then
										table.remove(list, index)
										break
									end
								end
							end)
						end)
					end)
				end),
			}):padding({ trailing = 14 }),
		}):grow(),
	}):padding(20)
end

return ui.App({
	title = "Repositories",
	width = 560,
	height = 600,
	minWidth = 420,
	minHeight = 320,
	theme = theme,
	body = Repositories,
})
