-- The panel itself. It only draws the model and reports clicks; window.luau acts.
-- It wears the class names of Tern's own sidebar (nav-group, nav-row, icon-btn),
-- so it follows Tern's look and the person's theme. panel.css adds only what Tern
-- has no name for.
local kit = tern.kit
local view = kit.view()
local sprite = require("sprite")

local STATE = {
	waiting_input = "Needs you",
	working = "Working",
	running = "Running",
	idle = "Ready",
	exited = "Ended",
	finished = "Finished",
}
local BUSY = { waiting_input = true, working = true, running = true }
local MOOD = { waiting_input = "needs", working = "working", running = "resting", idle = "resting", exited = "ended", finished = "finished" }


local function send(name, value)
	return function(ui) ui.send("panel", name, tostring(value or "")) end
end

local function icon(parent, key, name, label, click)
	local b = kit.el(parent, key, "button", {
		class = "icon-btn", title = label, ["aria-label"] = label, on = { click = click },
	})
	kit.glyph(b, "i", name, "glyph")
	return b
end

-- A heading as over Tern's list of tabs.
local function heading(parent, key, text, count)
	local head = kit.el(parent, key, "div", { class = "nav-head" })
	kit.el(head, "t", "span", { class = "lbl", role = "heading", ["aria-level"] = "2", text = text })
	kit.el(head, "n", "span", { class = "n", text = if count > 0 then tostring(count) else "" })
	return head
end

-- A one-line row: the row itself does `click`, its icons show on hover.
local function row(parent, key, glyph, text, title, click)
	local box = kit.el(parent, key, "div", { class = "nav-row line" })
	local go = kit.el(box, "go", "button", { class = "go", title = title, on = { click = click } })
	kit.glyph(go, "i", glyph, "glyph")
	kit.el(go, "t", "span", { class = "lbl", text = text })
	return kit.el(box, "acts", "div", { class = "acts" })
end

local function page(parent, item)
	local name = if item.shown then "hide" else "watch"
	local label = (if item.shown then "Hide " else "Watch ") .. item.title
	local acts = row(parent, "p" .. item.pane, "globe", item.title, item.url, send(name, item.pane))
	icon(acts, "b", if item.shown then "eye-off" else "eye", label, send(name, item.pane))
end

local function files(count)
	return count .. (if count == 1 then " changed file" else " changed files")
end

local function agent_row(parent, agent, pet)
	local menu = { { id = "go", label = "Go to agent" } }
	if agent.state ~= "exited" then
		table.insert(menu, { id = "message", label = "Message…" })
	end
	if agent.changed > 0 then
		table.insert(menu, { id = "changes", label = "Show " .. files(agent.changed) })
	end
	if BUSY[agent.state] then
		table.insert(menu, "-")
		table.insert(menu, { id = "stop", label = "Stop" })
	end
	local box = kit.el(parent, "a" .. agent.pane, "article", {
		class = "nav-row agent",
		["data-state"] = agent.state,
		on = {
			contextmenu = function(ui, ev, node) ui.menu(node.key, menu, { x = ev.clientX, y = ev.clientY }) end,
			menu = function(ui, ev)
				if ev.value ~= "" then
					ui.send("panel", ev.value, tostring(agent.pane))
				end
			end,
		},
	})
	local state = STATE[agent.state] or agent.state
	local go = kit.el(box, "go", "button", {
		class = "go",
		title = agent.name .. "\n" .. agent.folder .. (if agent.says ~= "" then "\n" .. agent.says else ""),
		["aria-label"] = "Go to " .. agent.name .. ", " .. state,
		on = { click = send("go", agent.pane) },
	})
	if pet then
		sprite.pet(go, "pet", pet, 2, MOOD[agent.state])
	end
	local lines = kit.el(go, "lines", "span", { class = "lines" })
	kit.el(lines, "name", "span", { class = "lbl", text = agent.name })
	local below = if agent.says ~= "" then agent.says else agent.folder
	kit.el(lines, "says", "span", {
		class = "says",
		text = if agent.changed > 0 then agent.changed .. " changed · " .. below else below,
	})
	kit.el(box, "state", "span", { class = "state", text = state })
	local acts = kit.el(box, "acts", "div", { class = "acts" })
	if agent.changed > 0 then
		icon(acts, "changes", "diff", "Show " .. files(agent.changed) .. " in " .. agent.folder, send("changes", agent.pane))
	end
	if agent.state ~= "exited" then
		icon(acts, "msg", "message", "Message " .. agent.name, send("message", agent.pane))
		if BUSY[agent.state] then
			icon(acts, "stop", "circle-stop", "Stop " .. agent.name, send("stop", agent.pane))
		end
	end
	for _, item in agent.pages do
		page(parent, item)
	end
end

local function draw(ui, model)
	view.render(ui, "", nil, function(root)
		local panel = kit.el(root, "panel", "section", { class = "agents", ["aria-label"] = "Agents" })
		local busy = 0
		for _, agent in model.agents do
			if BUSY[agent.state] then
				busy += 1
			end
		end
		local group = kit.el(panel, "group", "div", { class = "nav-group" })
		local head = heading(group, "head", "Agents", #model.agents)
		local rows = { { id = "settings", label = "Agent panel settings…" }, { id = "updates", label = "Check for updates" } }
		if busy > 0 then
			table.insert(rows, "-")
			table.insert(rows, { id = "stop_all", label = "Stop all agents" })
		end
		local more = icon(head, "more", "more", "More", function(ui, _ev, node) ui.menu(node.key, rows) end)
		kit.on(more, "menu", function(ui, ev)
			if ev.value ~= "" then
				ui.send("panel", ev.value, "")
			end
		end)
		icon(head, "new", "plus", "New agent", send("new"))
		if #model.agents == 0 then
			local none = kit.el(group, "none", "div", { class = "none" })
			if model.pet then
				sprite.pet(none, "pet", model.pet, 4, "resting")
			end
			kit.el(none, "t", "span", { text = "No agents running" })
			kit.el(none, "new", "button", { class = "btn sm", text = "New agent", on = { click = send("new") } })
		end
		for _, agent in model.agents do
			agent_row(group, agent, model.pet)
		end
		if #model.loose > 0 then
			local loose = kit.el(panel, "loose", "div", { class = "nav-group" })
			heading(loose, "head", "Web pages", #model.loose)
			for _, item in model.loose do
				page(loose, item)
			end
		end
		if #model.earlier > 0 then
			local earlier = kit.el(panel, "earlier", "div", { class = "nav-group" })
			heading(earlier, "head", "Earlier", #model.earlier)
			for i, item in model.earlier do
				local acts = row(earlier, "e" .. item.key, "history", item.title, "Resume " .. item.title, send("resume", i))
				icon(acts, "r", "play", "Resume " .. item.title, send("resume", i))
				icon(acts, "x", "x", "Forget " .. item.title, send("forget", i))
			end
		end
	end)
end

return { mount = draw, update = draw, event = view.event }
