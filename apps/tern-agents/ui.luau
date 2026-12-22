-- The panel itself. It only draws the model and reports clicks; window.luau acts.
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

local function button(parent, key, text, name, value, label)
	kit.el(parent, key, "button", {
		class = "btn",
		text = text,
		["aria-label"] = label,
		on = { click = function(ui) ui.send("panel", name, tostring(value or "")) end },
	})
end

local function page(parent, item)
	local row = kit.el(parent, "p" .. item.pane, "div", { class = "page" })
	kit.el(row, "t", "span", { class = "ptitle", text = item.title, title = item.url })
	if item.shown then
		button(row, "b", "Hide", "hide", item.pane, "Hide " .. item.title)
	else
		button(row, "b", "Watch", "watch", item.pane, "Watch " .. item.title)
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
		local head = kit.el(panel, "head", "header", {})
		kit.el(head, "h", "h2", { text = "Agents" })
		if busy > 1 then
			button(head, "all", "Stop all", "stop_all")
		end
		button(head, "new", "New", "new", nil, "New agent")
		if #model.agents == 0 then
			local none = kit.el(panel, "none", "div", { class = "none" })
			if model.pet then
				sprite.pet(none, "pet", model.pet, 4, "resting")
			end
			kit.el(none, "t", "p", { text = "No agents yet. Press New to start one." })
		end
		for _, agent in model.agents do
			local card = kit.el(panel, "a" .. agent.pane, "article", { class = "agent", ["data-state"] = agent.state })
			local who = kit.el(card, "who", "div", { class = "who" })
			if model.pet then
				sprite.pet(who, "pet", model.pet, 2, MOOD[agent.state])
			end
			local lines = kit.el(who, "lines", "div", { class = "lines" })
			local top = kit.el(lines, "top", "div", { class = "top" })
			button(top, "name", agent.name, "go", agent.pane, "Go to " .. agent.name)
			kit.el(top, "state", "span", { class = "state", text = STATE[agent.state] or agent.state })
			local under = kit.el(lines, "under", "div", { class = "top" })
			kit.el(under, "folder", "span", { class = "folder", text = agent.folder })
			if agent.changed > 0 then
				local files = agent.changed .. (if agent.changed == 1 then " changed file" else " changed files")
				button(under, "changed", files, "changes", agent.pane, "See " .. files .. " in " .. agent.folder)
			end
			if agent.says ~= "" then
				kit.el(card, "says", "p", { class = "says", text = agent.says })
			end
			for _, item in agent.pages do
				page(card, item)
			end
			if agent.state ~= "exited" then
				local acts = kit.el(card, "acts", "div", { class = "acts" })
				button(acts, "msg", "Message", "message", agent.pane, "Message " .. agent.name)
				if BUSY[agent.state] then
					button(acts, "stop", "Stop", "stop", agent.pane, "Stop " .. agent.name)
				end
			end
		end
		if #model.loose > 0 then
			kit.el(panel, "lh", "h3", { text = "Web pages" })
			for _, item in model.loose do
				page(panel, item)
			end
		end
		if #model.earlier > 0 then
			kit.el(panel, "eh", "h3", { text = "Earlier" })
			for i, item in model.earlier do
				local row = kit.el(panel, "e" .. item.key, "div", { class = "page" })
				kit.el(row, "t", "span", { class = "ptitle", text = item.title })
				button(row, "r", "Resume", "resume", i, "Resume " .. item.title)
				button(row, "x", "×", "forget", i, "Forget " .. item.title)
			end
		end
		local foot = kit.el(panel, "foot", "div", { class = "acts" })
		button(foot, "settings", "Settings", "settings")
		button(foot, "updates", "Check for updates", "updates")
	end)
end

return { mount = draw, update = draw, event = view.event }
