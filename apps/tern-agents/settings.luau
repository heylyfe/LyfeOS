-- The settings window: the pets, a place to draw one, and the add-on that
-- shows how much of the person's Claude or Codex limit is left. It only asks;
-- window.luau stores and installs.
local kit = tern.kit
local view = kit.view()
local sprite = require("sprite")

local SIZE = sprite.size
local CELL = 18 -- px a pixel in the drawing grid, which settings.css makes 16 of these wide
local EMPTY = string.rep(".", SIZE * SIZE)

local model
local draft -- the pet being drawn, nil while choosing
local code = nil -- the pasted pet's text while adding one

local function send(ui, name, value)
	ui.send("window", name, value or "")
end

local function button(parent, key, text, click, opts)
	opts = opts or {}
	return kit.el(parent, key, "button", {
		class = "btn" .. (if opts.main then " main" else ""),
		text = text,
		disabled = opts.disabled and "" or nil,
		["aria-pressed"] = opts.pressed ~= nil and tostring(opts.pressed) or nil,
		on = { click = click },
	})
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

local function maker(card)
	local body = kit.el(card, "maker", "div", { class = "maker" })
	local left = kit.el(body, "left", "div", { class = "col" })
	local pics = kit.el(left, "pics", "div", { class = "row" })
	for _, pic in { { "a", "Picture 1" }, { "b", "Picture 2" } } do
		button(pics, pic[1], pic[2], function(ui)
			draft.at = pic[1]
			render(ui)
		end, { pressed = draft.at == pic[1] })
	end
	button(pics, "copy", "Copy 1 to 2", function(ui)
		remember()
		draft.pics.b = draft.pics.a
		draft.at = "b"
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

	local right = kit.el(body, "right", "div", { class = "col side" })
	kit.field(right, "name", {
		class = "field",
		value = draft.name,
		placeholder = "Pet's name",
		["aria-label"] = "Pet's name",
		maxlength = "24",
		on = {
			input = function(ui, ev)
				draft.name = ev.value
				render(ui)
			end,
		},
	})
	local inks = kit.el(right, "inks", "div", { class = "inks", role = "group", ["aria-label"] = "Colours" })
	for _, colour in sprite.colours do
		kit.el(inks, colour[1], "button", {
			class = "ink",
			canvas = { { "rect", 2, 2, 20, 20, fill = colour[3], radius = 5 } },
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
	local tools = kit.el(right, "tools", "div", { class = "row" })
	button(tools, "rub", "Rubber", function(ui)
		draft.ink = "."
		render(ui)
	end, { pressed = draft.ink == "." })
	button(tools, "undo", "Undo", function(ui)
		local was = table.remove(draft.undo)
		if was then
			draft.pics = was
		end
		render(ui)
	end, { disabled = #draft.undo == 0 })
	button(tools, "clear", "Clear", function(ui)
		remember()
		draft.pics[draft.at] = EMPTY
		render(ui)
	end)
	local look = kit.el(right, "look", "div", { class = "look" })
	for _, mood in { { "resting", "Ready" }, { "working", "Working" }, { "needs", "Needs you" } } do
		local one = kit.el(look, mood[1], "div", { class = "mood" })
		sprite.pet(one, "pet", both(), 3, mood[1])
		kit.el(one, "t", "span", { text = mood[2] })
	end
	local ends = kit.el(right, "ends", "div", { class = "row end" })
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
	end, { main = true, disabled = not ready })
end

-- Choosing

local function chooser(card)
	local tiles = kit.el(card, "tiles", "div", { class = "tiles", role = "radiogroup", ["aria-label"] = "Pet" })
	local mine
	for _, pet in model.pets do
		local on = pet.id == model.pet
		if on then
			mine = pet
		end
		local tile = kit.el(tiles, pet.id, "button", {
			class = "tile",
			role = "radio",
			["aria-checked"] = tostring(on),
			on = { click = function(ui) send(ui, "choose", pet.id) end },
		})
		sprite.pet(tile, "pet", pet, 3, if on then "working" else "resting")
		kit.el(tile, "t", "span", { class = "tname", text = pet.name })
	end
	local none = kit.el(tiles, "none", "button", {
		class = "tile",
		role = "radio",
		["aria-checked"] = tostring(model.pet == ""),
		on = { click = function(ui) send(ui, "choose", "") end },
	})
	kit.el(none, "t", "span", { class = "tname", text = "No pet" })

	local acts = kit.el(card, "acts", "div", { class = "row" })
	button(acts, "make", "Make a pet", function(ui)
		code = nil
		begin()
		render(ui)
	end, { main = true })
	button(acts, "add", "Add a pet", function(ui)
		code = if code then nil else ""
		render(ui)
	end, { pressed = code ~= nil })
	if mine then
		button(acts, "edit", if mine.own then "Edit" else "Copy and edit", function(ui)
			code = nil
			begin(mine, if mine.own then mine.id else nil)
			render(ui)
		end)
		button(acts, "share", "Copy pet code", function(ui) send(ui, "share", mine.id) end)
		if mine.own then
			button(acts, "delete", "Delete", function(ui)
				ui.confirm(card.key, {
					title = "Delete " .. mine.name .. "?",
					message = "This can't be undone.",
					confirm = "Delete",
					destructive = true,
				})
			end)
		end
	end
	if code then
		local add = kit.el(card, "adding", "div", { class = "row" })
		kit.field(add, "code", {
			class = "field",
			value = code,
			placeholder = "Paste a pet code (it starts with PET1)",
			["aria-label"] = "Pet code",
			on = { input = function(_, ev) code = ev.value end },
		})
		button(add, "go", "Add", function(ui)
			send(ui, "add", code)
			code = nil
			render(ui)
		end, { main = true })
	end
end

local QUOTA = {
	no = "See how much of your Claude or Codex limit is left. This installs Agent quota, a free add-on by ohmy-july. It asks before it reads anything.",
	busy = "Installing…",
	yes = "Agent quota is installed. Open it to choose Claude or Codex.",
}

function render(ui)
	view.render(ui, "", nil, function(root)
		local card = kit.el(root, "card", "div", {
			class = "card",
			role = "dialog",
			tabindex = "-1",
			["aria-label"] = "Agent panel settings",
			on = {
				confirm = function(ui, ev)
					if ev.value == "confirm" then
						send(ui, "delete", model.pet)
					end
				end,
			},
		})
		local head = kit.el(card, "head", "header", { class = "row" })
		kit.el(head, "h", "h2", { text = if draft then "Make a pet" else "Agent panel settings" })
		if draft then
			maker(card)
			return
		end
		button(head, "close", "Done", function(ui) send(ui, "close") end)
		kit.el(card, "ph", "h3", { text = "Pet" })
		kit.el(card, "pp", "p", { class = "hint", text = "It sits beside each agent and shows how that agent is doing." })
		chooser(card)
		kit.el(card, "qh", "h3", { text = "Usage left" })
		local quota = kit.el(card, "quota", "div", { class = "row" })
		kit.el(quota, "t", "p", { class = "hint", text = QUOTA[model.quota] })
		if model.quota == "no" then
			button(quota, "install", "Install", function(ui) send(ui, "install") end)
		elseif model.quota == "yes" then
			button(quota, "open", "Open", function(ui) send(ui, "quota") end)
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
