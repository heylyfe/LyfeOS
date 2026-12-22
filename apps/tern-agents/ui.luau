-- The panel itself. It only draws the model and reports clicks; window.luau acts.
local kit = tern.kit
local view = kit.view()

local STATE = {
	waiting_input = "Needs you",
	working = "Working",
	idle = "Ready",
	exited = "Ended",
}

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
			if agent.state == "working" or agent.state == "waiting_input" then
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
			kit.el(panel, "none", "p", { class = "none", text = "No agents yet. Press New to start one." })
		end
		for _, agent in model.agents do
			local card = kit.el(panel, "a" .. agent.pane, "article", { class = "agent", ["data-state"] = agent.state })
			local top = kit.el(card, "top", "div", { class = "top" })
			button(top, "name", agent.name, "go", agent.pane, "Go to " .. agent.name)
			kit.el(top, "state", "span", { class = "state", text = STATE[agent.state] or agent.state })
			kit.el(card, "folder", "div", { class = "folder", text = agent.folder })
			if agent.says ~= "" then
				kit.el(card, "says", "p", { class = "says", text = agent.says })
			end
			for _, item in agent.pages do
				page(card, item)
			end
			if agent.state ~= "exited" then
				local acts = kit.el(card, "acts", "div", { class = "acts" })
				button(acts, "msg", "Message", "message", agent.pane, "Message " .. agent.name)
				if agent.state ~= "idle" then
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
		button(panel, "updates", "Check for updates", "updates")
	end)
end

return { mount = draw, update = draw, event = view.event }
