--!strict
-- Window half: reads the agents and their web pages from Tern, hands them to
-- the sidebar panel (ui.luau), and carries out what is clicked there.

local MOUNT = "agents"
local ORDER = { waiting_input = 1, working = 2, idle = 3, exited = 4 }

type Page = { pane: number, title: string, url: string, shown: boolean }
type Row = { pane: number, name: string, folder: string, state: string, says: string, pages: { Page } }

local pages: { [number]: { Page } } = {} -- by the agent's pane; 0: no agent known
local sent = ""

local function basename(path: string): string
	return string.match(path, "([^/\\]+)[/\\]*$") or path
end

-- One line, cut on a character boundary.
local function line(text: string?, max: number): string
	local flat = string.gsub(text or "", "%s+", " ")
	local cut = if utf8.len(flat) ~= nil then utf8.offset(flat, max + 1) else nil
	return if cut then string.sub(flat, 1, cut - 1) .. "…" else flat
end

local function name(cx: WindowCx, agent: AgentBlock): string
	for _, pane in cx.session:panes() do
		if pane.pane == agent.pane then
			return line(pane.title, 60)
		end
	end
	return line(agent.command or "Agent", 60) -- in another session
end

local function refresh(cx: WindowCx)
	local rows: { Row } = {}
	local known: { [number]: boolean } = {}
	for _, agent in cx.agents:list() do
		known[agent.pane] = true
		table.insert(rows, {
			pane = agent.pane,
			name = name(cx, agent),
			folder = basename(agent.cwd),
			state = agent.state,
			says = line(agent.delivery_error or agent.last_message, 220),
			pages = pages[agent.pane] or {},
		})
	end
	table.sort(rows, function(a, b)
		local x, y = ORDER[a.state] or 9, ORDER[b.state] or 9
		return if x == y then a.pane < b.pane else x < y
	end)
	local loose: { Page } = {}
	for owner, list in pages do
		if not known[owner] then
			table.move(list, 1, #list, #loose + 1, loose)
		end
	end
	table.sort(loose, function(a, b) return a.pane < b.pane end)
	local model = { agents = rows, loose = loose }
	local now = tern.json.encode(model)
	if now ~= sent then
		sent = now
		tern.ui.update(MOUNT, model)
	end
end

-- Only pages an agent drives are listed; the person's own pages are left out.
local function look(cx: WindowCx)
	cx.browser:call({ op = "blocks" }):next(function(result: BrowserResult?, _err, cx: WindowCx)
		local found: { [number]: { Page } } = {}
		local ok = result and result.ok
		for _, block in (if ok then (ok :: any).blocks or ok else {}) :: { any } do
			if type(block) == "table" and block.driven then
				local owner = block.owner or 0
				found[owner] = found[owner] or {}
				table.insert(found[owner], {
					pane = block.block,
					title = line(if block.title and block.title ~= "" then block.title else block.url, 60),
					url = line(block.url, 120),
					shown = block.shown == true,
				})
			end
		end
		pages = found
		refresh(cx)
	end)
	refresh(cx)
end

local function message(cx: WindowCx, pane: number)
	local who = "this agent"
	for _, agent in cx.agents:list() do
		if agent.pane == pane then
			who = name(cx, agent)
		end
	end
	cx:prompt({ placeholder = "Message " .. who, icon = "sparkle", action = "send" }):next(function(text: string?, _err, cx: WindowCx)
		if text == nil or string.match(text, "%S") == nil then
			return
		end
		local ok, answer = pcall(function() return cx.agents:try_ask(pane, text) end)
		if not ok then
			cx:toast("error", "This agent can't take messages from the panel", "Click its name and type there.")
		elseif answer.status == "busy" then
			cx:toast("warning", "Not sent", "It still has an earlier message to read.")
		elseif answer.status == "exited" then
			cx:toast("warning", "Not sent", "This agent has ended.")
		end
	end)
end

-- `MAJOR.MINOR.PATCH` alone: the answer comes from the network and goes into a prompt.
local function version(text: any): { number }?
	if type(text) ~= "string" then
		return nil
	end
	local a, b, c = string.match(text, "^(%d+)%.(%d+)%.(%d+)$")
	return if a then { tonumber(a) :: number, tonumber(b) :: number, tonumber(c) :: number } else nil
end

local function newer(a: { number }, b: { number }): boolean
	for i = 1, 3 do
		if a[i] ~= b[i] then
			return a[i] > b[i]
		end
	end
	return false
end

-- Tern updates are tested by an agent first; the person installs them.
local function ping(cx: WindowCx, now: string, latest: string)
	cx.agents:start({
		cwd = "~",
		prompt = string.format(
			"Tern %s is out and I run %s. Check that it doesn't break my agent panel, and don't install it. "
				.. "Download the official build %s from https://build.stencil.so into a new temporary folder and check its SHA-256 "
				.. "against that release's signed manifest (Tern's own install script shows how). With that copy of tern, run "
				.. "`tern plugin test` on the folder %q%s. Never use a different download, and change nothing in that folder. "
				.. "Then tell me in plain words: safe to update, or what broke.",
			latest,
			now,
			latest,
			tern.plugin.dir,
			if tern.runtime.os == "windows" then " with only its tests/load.txt, because the other test needs a Unix shell" else ""
		),
	})
	cx:toast("info", "Tern " .. latest .. " is out", "An agent is testing it with your panel.")
end

local checking = false
local function check_updates(cx: WindowCx)
	if checking then
		return
	end
	local function failed(cx: WindowCx, why: string)
		checking = false
		cx:toast("error", "Couldn't check for updates", why)
	end
	-- Raises when `tern` is not on PATH, where Tern's installers put it.
	local started = pcall(tern.process.run, { "tern", "--version" }, { timeout_ms = 10000 }, function(result, cx)
		local now = string.match(result.stdout, "^tern (%S+)")
		local url = "https://build.stencil.so/api/products/tern/latest/" .. tern.runtime.os .. "-x86_64?channel=stable"
		tern.fetch(url, { timeout_ms = 15000 }, function(answer, cx)
			local ok, body = pcall(tern.json.decode, answer.body)
			local latest = if ok and type(body) == "table" and type(body.build) == "table" then body.build.version else nil
			local mine, theirs = version(now), version(latest)
			if mine == nil or theirs == nil then
				failed(cx :: WindowCx, "Check your internet connection and try again.")
				return
			end
			checking = false
			if newer(theirs, mine) then
				ping(cx :: WindowCx, now :: string, latest)
			else
				(cx :: WindowCx):toast("success", "Tern is up to date", "You have " .. (now :: string) .. ".")
			end
		end)
	end)
	if not started then
		failed(cx, "Tern's own command wasn't found. Install Tern with its installer.")
		return
	end
	checking = true
	cx:toast("info", "Checking for updates")
end

local function act(ev: { ev: string, value: string }, cx: WindowCx)
	if ev.ev == "new" then
		cx:action("new_agent_block")
		return
	elseif ev.ev == "updates" then
		check_updates(cx)
		return
	elseif ev.ev == "stop_all" then
		for _, agent in cx.agents:list() do
			if agent.state == "working" or agent.state == "waiting_input" then
				cx.agents:interrupt(agent.pane)
			end
		end
		return
	end
	local pane = tonumber(ev.value)
	if pane == nil then
		return
	end
	if ev.ev == "go" then
		cx.layout:focus(pane)
	elseif ev.ev == "message" then
		message(cx, pane)
	elseif ev.ev == "stop" then
		cx.agents:interrupt(pane)
	elseif ev.ev == "watch" then
		cx.layout:unpark(pane, { focus = false })
	elseif ev.ev == "hide" then
		cx.layout:park(pane)
	end
	look(cx)
end

local function show()
	sent = ""
	tern.ui.mount(MOUNT, {
		slot = "sidebar.panel",
		model = { agents = {}, loose = {} },
		event = function(ev, cx)
			-- What was clicked can be gone by now.
			local ok, why = pcall(act, ev, cx)
			if not ok then
				tern.log.warn("panel action failed", why)
				cx:toast("warning", "That didn't work", "The agent or page may have closed.")
			end
		end,
	})
end

show()

-- The panel lives in the sidebar, which Tern shows while tabs are on the side.
tern.command({
	id = "show",
	title = "Show agent panel",
	icon = "sparkle",
	run = function(cx) cx:action("tabs:vertical") end,
})

local function tick()
	tern.timer(1000, function(cx)
		look(cx :: WindowCx)
		tick()
	end)
end
tick()

tern.on("window_start", look)
tern.on("agent_state", function(_ev, cx: WindowCx) look(cx) end)
tern.on("agent_finished", function(_ev, cx: WindowCx) look(cx) end)
