--!strict
-- Window half: reads the agents and their web pages from Tern, hands them to
-- the sidebar panel (ui.luau), and carries out what is clicked there and in
-- the settings (settings.luau).

local pets = require("./pets")

local MOUNT = "agents"
local SETTINGS = "settings"
local ORDER = { waiting_input = 1, finished = 2, working = 3, running = 4, idle = 5, exited = 6 }
-- Agents typed into a normal terminal, which Tern doesn't list itself.
local KNOWN = { claude = true, codex = true, gemini = true, copilot = true, opencode = true }
-- How each brings back its newest chat in a folder, and how it shows a list to pick from.
local RESUME = {
	claude = { name = "Claude Code", last = " --continue", pick = " --resume" },
	codex = { name = "Codex", last = " resume --last", pick = " resume" },
}
local EARLIER_MAX = 5
local GIT_MS = 10000
local SETTLE_MS = 4000
-- The version whose code was read before it was offered here (licence 0BSD).
local QUOTA_URL = "https://github.com/ohmy-july/tern-agent-quota"
local QUOTA_COMMIT = "3109ebdee1b6c6e37aa3a249ff9907b58430306c"

type Page = { pane: number, title: string, url: string, shown: boolean }
type Row = {
	pane: number, name: string, folder: string, state: string, says: string, changed: number, pages: { Page },
}
-- `shell`: typed into a terminal, so Tern's agent calls don't reach it. `run`
-- tells one run in a pane from the next: an agent block's process id, or for a
-- terminal when Tern's background service started, as that starts it again.
type Found = {
	pane: number, name: string, command: string, cwd: string, state: string, says: string, run: number?, shell: boolean,
}
-- An agent as remembered on disk, to offer it again after a restart.
type Seen = { kind: string, exe: string, cwd: string, run: number?, pane: number }
type Gone = Seen & { count: number }

local pages: { [number]: { Page } } = {} -- by the agent's pane; 0: no agent known
local unseen: { [number]: boolean } = {} -- agents that finished while the person looked elsewhere
local states: { [number]: string } = {} -- terminals' agents at the last look
-- Tern calls a terminal busy while anything runs in it, unless the program
-- says when it works. One that was seen at rest does say so.
local reports: { [number]: boolean } = {}
local changed: { [string]: number } = {} -- changed files, by folder
local daemon: number? = nil -- when Tern's background service started
local tern_exe = "tern" -- its program, which needn't be on PATH
local settled = false -- a window that just opened doesn't show every pane yet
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

-- The program a command line starts: its first word as typed, and its plain name.
local function program(command: string?): (string, string)
	local exe = string.match(command or "", "^%s*(%S+)") or ""
	local plain = string.lower(basename(exe))
	return exe, (string.gsub(plain, "%.%a+$", ""))
end

local function agents(cx: WindowCx): { Found }
	local found: { Found } = {}
	local known: { [number]: boolean } = {}
	local titles: { [number]: string } = {}
	local panes = cx.session:panes()
	for _, pane in panes do
		titles[pane.pane] = pane.title
	end
	for _, agent in cx.agents:list() do
		known[agent.pane] = true
		table.insert(found, {
			pane = agent.pane,
			name = line(titles[agent.pane] or agent.command or "Agent", 60),
			command = agent.command or "",
			cwd = agent.cwd,
			state = agent.state,
			says = line(agent.delivery_error or agent.last_message, 220),
			run = agent.pid,
			shell = false,
		})
	end
	for _, pane in panes do
		if not known[pane.pane] and pane.kind == "terminal" and pane.exited == nil then
			local command = if pane.running then pane.running.line elseif pane.at_prompt then "" else pane.program or ""
			local _, plain = program(command)
			if KNOWN[plain] then
				if not pane.busy then
					reports[pane.pane] = true
				end
				table.insert(found, {
					pane = pane.pane,
					name = line(if pane.title ~= "" then pane.title else plain, 60),
					command = command,
					cwd = pane.cwd or "",
					state = if pane.alert then "waiting_input" elseif not pane.busy then "idle" elseif reports[pane.pane] then "working" else "running",
					says = "",
					run = daemon,
					shell = true,
				})
			end
		end
	end
	return found
end

local function find(cx: WindowCx, pane: number): Found?
	for _, agent in agents(cx) do
		if agent.pane == pane then
			return agent
		end
	end
	return nil
end

-- The stored value of the type asked for: the file can be edited or damaged.
local function stored(key: string): { any }
	local ok, value = pcall(tern.kv.get, key)
	return if ok and type(value) == "table" then value else {}
end

-- Remembers Claude Code and Codex, and lists those that went away as
-- "Earlier". Tern itself brings omp's chats back.
local function remember(found: { Found })
	local live: { [number]: Found } = {}
	for _, agent in found do
		if agent.state ~= "exited" then
			live[agent.pane] = agent
		end
	end
	local gone = stored("earlier") :: { Gone }
	local now: { Seen } = {}
	local same = true
	local kept: { [number]: boolean } = {}
	for _, seen in stored("seen") :: { Seen } do
		local agent = live[seen.pane]
		-- After a restart Tern runs the agent again in its pane, with an empty chat.
		if agent and (agent.run == nil or seen.run == nil or agent.run == seen.run) then
			kept[seen.pane] = true
			seen.run = seen.run or agent.run
			table.insert(now, seen)
			continue
		end
		same = false
		local entry: Gone = {
			kind = seen.kind, exe = seen.exe, cwd = seen.cwd, run = seen.run, pane = seen.pane, count = 1,
		}
		for i, other in gone do
			if other.kind == seen.kind and other.cwd == seen.cwd then
				entry.count += other.count
				table.remove(gone, i)
				break
			end
		end
		table.insert(gone, 1, entry)
		gone[EARLIER_MAX + 1] = nil
	end
	for _, agent in found do
		local exe, kind = program(agent.command)
		if live[agent.pane] and RESUME[kind] and not kept[agent.pane] then
			same = false
			table.insert(now, {
				kind = kind,
				-- Typed again later, so only a plain path.
				exe = if string.match(exe, "^[%w%._/\\:~%-]+$") then exe else kind,
				cwd = agent.cwd, run = agent.run, pane = agent.pane,
			})
		end
	end
	if not same then
		tern.kv.set("seen", tern.json.array(now))
		tern.kv.set("earlier", tern.json.array(gone))
	end
end

local function own_pets(): { pets.Pet }
	local list: { pets.Pet } = {}
	for _, saved in stored("pets") do
		if type(saved) == "table" and type(saved.id) == "string" and type(saved.code) == "string" then
			local pet = pets.decode(saved.code, saved.id)
			if pet then
				table.insert(list, pet)
			end
		end
	end
	return list
end

local function chosen(): string
	local ok, id = pcall(tern.kv.get, "pet")
	return if ok and type(id) == "string" then id else "cat"
end

local function pet_named(id: string): pets.Pet?
	for _, list in { pets.all, own_pets() } do
		for _, pet in list do
			if pet.id == id then
				return pet
			end
		end
	end
	return nil
end

local function refresh(cx: WindowCx)
	local rows: { Row } = {}
	local known: { [number]: boolean } = {}
	local found = agents(cx)
	local focused = cx.session:focused()
	for _, agent in found do
		known[agent.pane] = true
		if agent.shell then
			if states[agent.pane] == "working" and agent.state == "idle" then
				unseen[agent.pane] = true
			end
			states[agent.pane] = agent.state
		end
		if agent.pane == focused or agent.state ~= "idle" then
			unseen[agent.pane] = nil
		end
		table.insert(rows, {
			pane = agent.pane,
			name = agent.name,
			folder = basename(agent.cwd),
			state = if unseen[agent.pane] then "finished" else agent.state,
			says = agent.says,
			changed = changed[agent.cwd] or 0,
			pages = pages[agent.pane] or {},
		})
	end
	for _, list in { unseen, states, reports } :: { { [number]: any } } do
		for pane in list do
			if not known[pane] then
				list[pane] = nil
			end
		end
	end
	if settled then
		remember(found)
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
	local earlier = {}
	for _, item in stored("earlier") :: { Gone } do
		table.insert(earlier, { key = item.kind .. item.cwd, title = RESUME[item.kind].name .. " in " .. basename(item.cwd) })
	end
	local model = { agents = rows, loose = loose, earlier = earlier, pet = pet_named(chosen()) }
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

-- Counts each folder's changed files. Agents that share a folder share the number.
local counting = false
local function count_changes(cx: WindowCx)
	if counting then
		return
	end
	local folders: { [string]: boolean } = {}
	for _, agent in agents(cx) do
		if agent.cwd ~= "" and agent.state ~= "exited" then
			folders[agent.cwd] = true
		end
	end
	local left = 0
	for folder in folders do
		left += 1
		counting = true
		cx.git:status(folder):next(function(status: GitStatus?, _err, cx: WindowCx)
			local files: { [string]: boolean } = {}
			local count = 0
			for _, list in if status then { status.staged, status.unstaged, status.conflicts } else {} do
				for _, file in list do
					if not files[file.path] then
						files[file.path] = true
						count += 1
					end
				end
			end
			changed[folder] = count -- 0 for a folder without Git
			left -= 1
			counting = left > 0
			refresh(cx)
		end)
	end
end

local function message(cx: WindowCx, pane: number)
	local agent = find(cx, pane)
	if agent == nil then
		return
	end
	cx:prompt({ placeholder = "Message " .. agent.name, icon = "sparkle", action = "send" }):next(function(text: string?, _err, cx: WindowCx)
		if text == nil or string.match(text, "%S") == nil then
			return
		end
		if agent.shell then
			if find(cx, pane) == nil then -- never type into the bare shell
				cx:toast("warning", "Not sent", "This agent has ended.")
				return
			end
			cx:run(pane, text)
			-- Enter on its own, or the agent takes it as part of pasted text.
			tern.timer(150, function(cx)
				if find(cx :: WindowCx, pane) then
					(cx :: WindowCx):run(pane, "\r")
				end
			end)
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

local function stop(cx: WindowCx, agent: Found)
	if agent.shell then
		cx:run(agent.pane, "\x03")
	else
		cx.agents:interrupt(agent.pane)
	end
end

local function resume(cx: WindowCx, index: number)
	local gone = stored("earlier") :: { Gone }
	local item = table.remove(gone, index)
	local how = if item then RESUME[item.kind] else nil
	if item == nil or how == nil then
		return
	end
	-- "The newest chat here" is only the right one when no other agent used the folder.
	local alone = item.count == 1
	for _, agent in agents(cx) do
		local _, kind = program(agent.command)
		if kind == item.kind and agent.cwd == item.cwd then
			alone = false
		end
	end
	cx.layout:new_tab({ cwd = item.cwd, command = item.exe .. (if alone then how.last else how.pick) })
	tern.kv.set("earlier", tern.json.array(gone))
end

local function next_agent(cx: WindowCx)
	local focused = cx.session:focused()
	local best: Found? = nil
	for _, agent in agents(cx) do
		if agent.pane ~= focused then
			if agent.state == "waiting_input" then
				best = agent
				break
			elseif unseen[agent.pane] and best == nil then
				best = agent
			end
		end
	end
	if best then
		cx.layout:focus(best.pane)
	else
		cx:toast("info", "No agent needs you")
	end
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
			if tern.runtime.os == "windows" then " without its tests/panel.txt, because that one needs a Unix shell" else ""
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
	-- Raises when the program isn't there.
	local started = pcall(tern.process.run, { tern_exe, "--version" }, { timeout_ms = 10000 }, function(result, cx)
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

-- Settings

local quota = "no"
local function settings_model()
	local list = {}
	local own = own_pets()
	for _, pet in pets.all do
		table.insert(list, { id = pet.id, name = pet.name, a = pet.a, b = pet.b, own = false })
	end
	for _, pet in own do
		table.insert(list, { id = pet.id, name = pet.name, a = pet.a, b = pet.b, own = true })
	end
	return { pets = list, pet = chosen(), quota = quota }
end

local function redraw()
	tern.ui.update(SETTINGS, settings_model())
end

-- Runs each command after the one before it worked.
local function steps(list: { { string } }, done: (ok: boolean, why: string, cx: WindowCx) -> ())
	local function run(i: number, cx: WindowCx)
		if list[i] == nil then
			done(true, "", cx)
			return
		end
		-- Raises when the program isn't there.
		local ok, why = pcall(tern.process.run, list[i], { timeout_ms = 120000 }, function(result, cx)
			if result.status == 0 then
				run(i + 1, cx :: WindowCx)
			else
				done(false, line(result.stderr, 160), cx :: WindowCx)
			end
		end)
		if not ok then
			done(false, line(tostring(why), 160), cx)
		end
	end
	return function(cx: WindowCx)
		run(1, cx)
	end
end

local function install_quota(cx: WindowCx)
	if quota ~= "no" then
		return
	end
	quota = "busy"
	redraw()
	local dir = tern.plugin.data .. "/agent-quota"
	if tern.fs.exists(dir) then
		tern.fs.remove(dir)
	end
	-- Tern loads every plugin again after an install, which closes the settings.
	tern.kv.set("reopen", true)
	steps({
		{ "git", "init", "--quiet", dir },
		{ "git", "-C", dir, "fetch", "--quiet", "--depth", "1", QUOTA_URL, QUOTA_COMMIT },
		{ "git", "-C", dir, "checkout", "--quiet", "FETCH_HEAD" },
		{ tern_exe, "plugin", "install", dir },
	}, function(ok, why, cx)
		quota = if ok then "yes" else "no"
		if not ok then
			tern.kv.set("reopen", false)
			cx:toast("error", "Couldn't install Agent quota", why)
		end
		pcall(redraw) -- the settings may be closed
	end)(cx)
end

local function save_pet(cx: WindowCx, id: string, code: string)
	local list = stored("pets")
	local new = id == ""
	if new then
		local top = 0
		for _, saved in list do
			top = math.max(top, tonumber(string.match(tostring(saved.id), "^own(%d+)$")) or 0)
		end
		id = "own" .. top + 1
	end
	local pet = pets.decode(code, id)
	if pet == nil then
		cx:toast("warning", "That isn't a pet code", "Copy the whole code. It starts with PET1.")
		return
	end
	local saved = { id = id, code = pets.encode(pet) }
	if new then
		table.insert(list, saved)
	else
		for i, other in list do
			if other.id == id then
				list[i] = saved
			end
		end
	end
	tern.kv.set("pets", tern.json.array(list))
	tern.kv.set("pet", id)
end

local function set(ev: { ev: string, value: string }, cx: WindowCx)
	if ev.ev == "close" then
		tern.ui.unmount(SETTINGS)
		return
	elseif ev.ev == "choose" then
		tern.kv.set("pet", ev.value)
	elseif ev.ev == "add" then
		save_pet(cx, "", ev.value)
	elseif ev.ev == "save" then
		local id, code = string.match(ev.value, "^(%w*)|(.*)$")
		save_pet(cx, id or "", code or "")
	elseif ev.ev == "delete" then
		local list = stored("pets")
		for i, saved in list do
			if saved.id == ev.value then
				table.remove(list, i)
				tern.kv.set("pets", tern.json.array(list))
				tern.kv.set("pet", "cat")
				break
			end
		end
	elseif ev.ev == "share" then
		local pet = pet_named(ev.value)
		if pet then
			cx:copy(pets.encode(pet))
			cx:toast("success", "Pet code copied", "Send it to someone, and they can press Add a pet.")
		end
	elseif ev.ev == "install" then
		install_quota(cx)
	elseif ev.ev == "quota" then
		tern.ui.unmount(SETTINGS)
		if cx:new_block("agent-quota.quota") == nil then
			cx:toast("warning", "Agent quota isn't ready", "Look at it in Tern's Settings, under Plugins.")
		end
		return
	end
	redraw()
	refresh(cx)
end

local function guarded(what: (any, WindowCx) -> ())
	return function(ev, cx)
		-- What was clicked can be gone by now.
		local ok, why = pcall(what, ev, cx)
		if not ok then
			tern.log.warn("panel action failed", why)
			cx:toast("warning", "That didn't work", "The agent or page may have closed.")
		end
	end
end

local function open_settings()
	tern.ui.mount(SETTINGS, { ui = "settings", slot = "overlay.modal", model = settings_model(), event = guarded(set) })
	pcall(tern.process.run, { tern_exe, "plugin", "list", "--json" }, { timeout_ms = 10000 }, function(result, _cx)
		local ok, body = pcall(tern.json.decode, result.stdout)
		if quota ~= "busy" and ok and type(body) == "table" and type(body.plugins) == "table" then
			quota = "no"
			for _, plugin in body.plugins do
				if plugin.id == "agent-quota" then
					quota = "yes"
				end
			end
			pcall(redraw)
		end
	end)
end

local function act(ev: { ev: string, value: string }, cx: WindowCx)
	if ev.ev == "new" then
		cx:action("new_agent_block")
		return
	elseif ev.ev == "updates" then
		check_updates(cx)
		return
	elseif ev.ev == "settings" then
		open_settings()
		return
	elseif ev.ev == "stop_all" then
		for _, agent in agents(cx) do
			if agent.state ~= "idle" and agent.state ~= "exited" then
				stop(cx, agent)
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
		local agent = find(cx, pane)
		if agent then
			stop(cx, agent)
		end
	elseif ev.ev == "changes" then
		local agent = find(cx, pane)
		if agent then
			cx.git:open(agent.cwd, { how = "tab" }):next(function(_pane, err, cx: WindowCx)
				if err then
					cx:toast("error", "Couldn't show the changes", line(tostring(err), 160))
				end
			end)
		end
	elseif ev.ev == "resume" then
		resume(cx, pane)
	elseif ev.ev == "forget" then
		local gone = stored("earlier")
		table.remove(gone, pane)
		tern.kv.set("earlier", tern.json.array(gone))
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
		model = { agents = {}, loose = {}, earlier = {}, pet = pet_named(chosen()) },
		event = guarded(act),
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

tern.command({
	id = "next",
	title = "Go to the next agent that needs you",
	icon = "sparkle",
	keys = { "ctrl+alt+shift+z" },
	run = next_agent,
})

tern.command({
	id = "settings",
	title = "Agent panel settings",
	icon = "sparkle",
	run = open_settings,
})

local function tick_changes()
	tern.timer(GIT_MS, function(cx)
		count_changes(cx :: WindowCx)
		tick_changes()
	end)
end
tick_changes()

local function tick()
	tern.timer(1000, function(cx)
		look(cx :: WindowCx)
		tick()
	end)
end
tick()

-- shortcut: takes the oldest service when several run (another user's); their
-- chats then miss from Earlier after a restart.
tern.timer(SETTLE_MS, function(cx)
	(cx :: WindowCx).procs:list({ name = "tern", limit = 5000 }):next(function(list: ProcessList?)
		for _, process in if list then list.processes else {} do
			if process.command[2] == "daemon" then
				daemon = math.min(daemon or process.started, process.started)
				tern_exe = process.executable or tern_exe
			end
		end
		settled = true
	end)
end)

tern.on("window_start", function(cx: WindowCx)
	look(cx)
	count_changes(cx)
end)
tern.on("agent_state", function(_ev, cx: WindowCx) look(cx) end)
tern.on("agent_finished", function(ev, cx: WindowCx)
	if ev.result == "done" or ev.result == "failed" then
		unseen[ev.pane] = true -- unless the person is looking at it, see refresh
	end
	look(cx)
	count_changes(cx)
end)

if tern.kv.get("reopen") == true then
	tern.kv.set("reopen", false)
	quota = "yes"
	open_settings()
end
