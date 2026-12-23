-- The settings window: the pets, a place to draw one, and the add-on that
-- shows how much of the person's Claude or Codex limit is left. It only asks;
-- window.luau stores and installs. It wears the class names of Tern's own
-- Settings (pf-*, seg, btn), so it follows Tern's look and the person's theme;
-- settings.css adds only what Tern has no name for.
local kit = tern.kit
local view = kit.view()
local sprite = require("sprite")

local SIZE = sprite.size
local CELL = 18 -- px a pixel in the drawing grid, which settings.css makes 16 of these wide
local EMPTY = string.rep(".", SIZE * SIZE)

local model
local draft -- the pet being drawn, nil while choosing
local code = "" -- the pasted pet's text
local adds = 0 -- names the field anew after each Add, which empties it

local function send(ui, name, value)
	ui.send("window", name, value or "")
end

local function button(parent, key, text, click, opts)
	opts = opts or {}
	return kit.el(parent, key, "button", {
		class = "btn" .. (if opts.kind then " " .. opts.kind else ""),
		text = text,
		disabled = opts.disabled and "" or nil,
		on = { click = click },
	})
end

local function icon(parent, key, name, label, click, opts)
	opts = opts or {}
	local b = kit.el(parent, key, "button", {
		class = "icon-btn" .. (if opts.class then " " .. opts.class else "") .. (if opts.on then " on" else ""),
		title = label,
		["aria-label"] = label,
		["aria-pressed"] = opts.on ~= nil and tostring(opts.on) or nil,
		disabled = opts.disabled and "" or nil,
		on = { click = click },
	})
	kit.glyph(b, "i", name, "glyph")
	return b
end

-- A titled group of rows, as in Tern's Settings.
local function section(parent, key, title)
	local box = kit.el(parent, key, "section", { class = "pf-sec" })
	kit.el(box, "h", "h2", { class = "pf-sec-t", text = title })
	return kit.el(box, "rows", "div", { class = "pf-rows" })
end

-- A row: its name and one line of help. Returns where its controls go.
local function row(parent, key, name, hint, stack)
	local box = kit.el(parent, key, "div", { class = "pf-row" .. (if stack then " stack" else "") })
	local label = kit.el(box, "l", "div", { class = "pf-lbl" })
	kit.el(label, "t", "div", { class = "t", text = name })
	if hint then
		kit.el(label, "h", "div", { class = "h", text = hint })
	end
	return kit.el(box, "c", "div", { class = "pf-ctl" })
end

local render

-- Drawing

local function begin(pet, id)
	draft = {
		id = id or "",
		name = pet and pet.name or "",
		pics = { a = pet and pet.a or EMPTY, b = pet and pet.b or EMPTY },
		at = "a",
		ink = "0",
		x = 7,
		y = 7,
		undo = {},
		down = false,
	}
end

local function remember()
	table.insert(draft.undo, { a = draft.pics.a, b = draft.pics.b })
	if #draft.undo > 50 then
		table.remove(draft.undo, 1)
	end
end

local function dab(x, y)
	if x < 0 or y < 0 or x >= SIZE or y >= SIZE then
		return
	end
	local at = y * SIZE + x + 1
	local pixels = draft.pics[draft.at]
	if string.sub(pixels, at, at) ~= draft.ink then
		draft.pics[draft.at] = string.sub(pixels, 1, at - 1) .. draft.ink .. string.sub(pixels, at + 1)
	end
end

-- A pet with one picture still moves about.
local function both()
	return { a = draft.pics.a, b = if draft.pics.b == EMPTY then draft.pics.a else draft.pics.b }
end

-- Every pixel between two pointer places, so a quick stroke has no gaps.
local function stroke(x, y)
	local steps = math.max(math.abs(x - draft.x), math.abs(y - draft.y), 1)
	for i = 1, steps do
		dab(math.round(draft.x + (x - draft.x) * i / steps), math.round(draft.y + (y - draft.y) * i / steps))
	end
	draft.x, draft.y = x, y
end

local function grid()
	local items = {}
	for y = 0, SIZE - 1 do
		for x = y % 2, SIZE - 1, 2 do
			table.insert(items, { "rect", x * CELL, y * CELL, CELL, CELL, fill = "#d6d6dc" })
		end
	end
	table.move(sprite.picture(draft.pics[draft.at], CELL), 1, SIZE * SIZE, #items + 1, items)
	table.insert(items, {
		"rect", draft.x * CELL + 1, draft.y * CELL + 1, CELL - 2, CELL - 2, stroke = "--accent", width = 2,
	})
	return items
end

local function cell(ev)
	return math.clamp(ev.x // CELL, 0, SIZE - 1), math.clamp(ev.y // CELL, 0, SIZE - 1)
end

local MOVE = { left = { -1, 0 }, right = { 1, 0 }, up = { 0, -1 }, down = { 0, 1 } }

local function key(ui, ev)
	if ev.value == "dab" then
		remember()
		dab(draft.x, draft.y)
	else
		local by = MOVE[ev.value]
		draft.x = math.clamp(draft.x + by[1], 0, SIZE - 1)
		draft.y = math.clamp(draft.y + by[2], 0, SIZE - 1)
	end
	render(ui)
end

local function maker(doc)
	local body = kit.el(doc, "maker", "div", { class = "maker" })
	local left = kit.el(body, "left", "div", { class = "easel" })
	local bar = kit.el(left, "bar", "div", { class = "bar" })
	local pics = kit.el(bar, "pics", "div", { class = "seg mode-seg", role = "radiogroup", ["aria-label"] = "Picture" })
	for _, pic in { { "a", "Picture 1" }, { "b", "Picture 2" } } do
		kit.el(pics, pic[1], "button", {
			class = if draft.at == pic[1] then "on" else "",
			role = "radio",
			["aria-checked"] = tostring(draft.at == pic[1]),
			text = pic[2],
			on = {
				click = function(ui)
					draft.at = pic[1]
					render(ui)
				end,
			},
		})
	end
	icon(bar, "copy", "copy", "Copy picture 1 to picture 2", function(ui)
		remember()
		draft.pics.b = draft.pics.a
		draft.at = "b"
		render(ui)
	end)
	icon(bar, "undo", "undo", "Undo", function(ui)
		local was = table.remove(draft.undo)
		if was then
			draft.pics = was
		end
		render(ui)
	end, { disabled = #draft.undo == 0 })
	icon(bar, "clear", "trash", "Clear this picture", function(ui)
		remember()
		draft.pics[draft.at] = EMPTY
		render(ui)
	end)
	kit.el(left, "grid", "div", {
		class = "grid",
		tabindex = "0",
		role = "application",
		["aria-label"] = "Drawing grid. Arrow keys move, Space draws.",
		canvas = grid(),
		keys = { left = "left", right = "right", up = "up", down = "down", space = "dab" },
		on = {
			shortcut = key,
			pointerdown = function(ui, ev)
				remember()
				draft.down = true
				draft.x, draft.y = cell(ev)
				dab(draft.x, draft.y)
				render(ui)
			end,
			pointermove = function(ui, ev)
				if draft.down then
					stroke(cell(ev))
					render(ui)
				end
			end,
			pointerup = function() draft.down = false end,
			pointercancel = function() draft.down = false end,
		},
	})

	local right = kit.el(body, "right", "div", { class = "pf-rows" })
	kit.field(row(right, "name", "Name", nil, true), "name", {
		class = "pf-in",
		value = draft.name,
		placeholder = "What is it called?",
		["aria-label"] = "Pet's name",
		maxlength = "24",
		on = {
			input = function(ui, ev)
				draft.name = ev.value
				render(ui)
			end,
		},
	})
	local inks = kit.el(row(right, "ink", "Colour", nil, true), "inks", "div", { class = "inks", role = "group", ["aria-label"] = "Colours" })
	for _, colour in sprite.colours do
		kit.el(inks, colour[1], "button", {
			class = "ink",
			canvas = { { "rect", 0, 0, 20, 20, fill = colour[3], radius = 5 } },
			title = colour[2],
			["aria-label"] = colour[2],
			["aria-pressed"] = tostring(draft.ink == colour[1]),
			on = {
				click = function(ui)
					draft.ink = colour[1]
					render(ui)
				end,
			},
		})
	end
	icon(inks, "rub", "eraser", "Eraser", function(ui)
		draft.ink = "."
		render(ui)
	end, { on = draft.ink == ".", class = "rub" })
	local look = kit.el(row(right, "look", "Preview", nil, true), "look", "div", { class = "look" })
	for _, mood in { { "resting", "Ready" }, { "working", "Working" }, { "needs", "Needs you" } } do
		local one = kit.el(look, mood[1], "div", { class = "mood" })
		sprite.pet(one, "pet", both(), 3, mood[1])
		kit.el(one, "t", "span", { text = mood[2] })
	end

	local ends = kit.el(doc, "ends", "div", { class = "ends" })
	button(ends, "cancel", "Cancel", function(ui)
		draft = nil
		render(ui)
	end)
	local ready = string.match(draft.name, "%S") ~= nil and draft.pics.a ~= EMPTY
	button(ends, "save", "Save pet", function(ui)
		local pics = both()
		local name = string.gsub(draft.name, "[|%c]", " ")
		send(ui, "save", draft.id .. "|PET1|" .. name .. "|" .. pics.a .. "|" .. pics.b)
		draft = nil
		render(ui)
	end, { kind = "accent", disabled = not ready })
end

-- Choosing

local function tile(tiles, key, name, on, click)
	local box = kit.el(tiles, key, "button", {
		class = "tile" .. (if on then " on" else ""),
		title = name,
		role = "radio",
		["aria-checked"] = tostring(on),
		on = { click = click },
	})
	local space = kit.el(box, "p", "span", { class = "space" })
	-- "Mochi the cat" is Mochi here; the row below the tiles says it in full.
	kit.el(box, "t", "span", { class = "tname", text = string.match(name, "^(.+) the ") or name })
	return space
end

local function chooser(doc)
	local rows = section(doc, "pets", "Pet")
	local tiles = kit.el(row(rows, "pick", "Your pet", "Sits beside each agent and shows how that agent is doing.", true), "tiles", "div", {
		class = "tiles", role = "radiogroup", ["aria-label"] = "Pet",
	})
	local mine
	for _, pet in model.pets do
		local on = pet.id == model.pet
		if on then
			mine = pet
		end
		local space = tile(tiles, pet.id, pet.name, on, function(ui) send(ui, "choose", pet.id) end)
		sprite.pet(space, "pet", pet, 3, if on then "working" else "resting")
	end
	tile(tiles, "none", "No pet", model.pet == "", function(ui) send(ui, "choose", "") end)

	if mine then
		local acts = row(rows, "mine", mine.name, if mine.own then "One of your own pets." else "Comes with the panel. Change a copy to make it yours.")
		if mine.own then
			button(acts, "delete", "Delete…", function(ui)
				ui.confirm(doc.key, {
					title = "Delete " .. mine.name .. "?",
					message = "This can't be undone.",
					confirm = "Delete",
					destructive = true,
				})
			end, { kind = "bad" })
		end
		button(acts, "share", "Copy code", function(ui) send(ui, "share", mine.id) end)
		button(acts, "edit", if mine.own then "Edit" else "Change a copy", function(ui)
			begin(mine, if mine.own then mine.id else nil)
			render(ui)
		end)
	end
	button(row(rows, "make", "Draw a pet", "Two small pictures that it switches between."), "make", "New pet", function(ui)
		begin()
		render(ui)
	end)
	local add = row(rows, "add", "Add a pet", "Paste the code someone sent you. It starts with PET1.")
	kit.field(add, "code" .. adds, {
		class = "pf-in",
		value = code,
		placeholder = "Pet code",
		["aria-label"] = "Pet code",
		on = {
			input = function(ui, ev)
				code = ev.value
				render(ui)
			end,
		},
	})
	button(add, "go", "Add", function(ui)
		send(ui, "add", code)
		code = ""
		adds += 1
		render(ui)
	end, { disabled = string.match(code, "%S") == nil })
end

local QUOTA = {
	no = "Shows how much of your Claude or Codex limit is left. Free, by ohmy-july. It asks before it reads anything.",
	busy = "Installing…",
	yes = "Installed. Open it to choose Claude or Codex.",
}

function render(ui)
	view.render(ui, "", nil, function(root)
		kit.el(root, "dim", "div", { class = "dim" })
		local card = kit.el(root, "card", "div", {
			class = "pf sheet wide on",
			role = "dialog",
			tabindex = "-1",
			["aria-label"] = "Agent panel settings",
		})
		icon(card, "close", "x", "Close", function(ui) send(ui, "close") end, { class = "pf-close" })
		local doc = kit.el(kit.el(card, "scroll", "div", { class = "pf-scroll" }), if draft then "draw" else "pick", "div", {
			class = "pf-doc",
			on = {
				confirm = function(ui, ev)
					if ev.value == "confirm" then
						send(ui, "delete", model.pet)
					end
				end,
			},
		})
		local head = kit.el(doc, "head", "header", { class = "pf-head" })
		kit.el(head, "h", "h1", { class = "pf-title", text = if draft then (if draft.id ~= "" then "Edit pet" else "New pet") else "Agent panel" })
		if draft then
			maker(doc)
			return
		end
		chooser(doc)
		local acts = row(section(doc, "usage", "Usage left"), "quota", "Agent quota", QUOTA[model.quota])
		if model.quota == "no" then
			button(acts, "install", "Install", function(ui) send(ui, "install") end)
		elseif model.quota == "yes" then
			button(acts, "open", "Open", function(ui) send(ui, "quota") end)
		end
	end)
end

local function draw(ui, now)
	model = now
	render(ui)
end

return {
	mount = function(ui, now)
		draw(ui, now)
		ui.focus("card")
	end,
	update = draw,
	event = view.event,
}
