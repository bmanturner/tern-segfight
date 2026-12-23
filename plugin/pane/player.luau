-- Plays a match in the pane, and shows how it ended. All of it happens here; the host half only
-- hands over the film.

local board = require("board")
local parts = require("parts")
local reel = require("reel")
local kit = tern.kit

local player = {}

-- A film lasts between these, in seconds, at normal speed.
local SHORTEST, LONGEST = 10, 34
local SMOOTH, CALM = 33, 80 -- milliseconds between two pictures
local SPEEDS = { [1] = 2, [2] = 4, [4] = 1 }
-- From the last frame to the result, in ticks' milliseconds.
local BEAT = 1400
local PICTURE_HEIGHT = 400

local on -- the film on show, or nil

function player.showing()
	return on ~= nil
end

local function stop_clock(ui)
	if on and on.clock then
		ui.cancel(on.clock)
		on.clock = nil
	end
end

function player.close(ui)
	stop_clock(ui)
	on = nil
end

-- Draws the rows that changed, or all of them.
local function paint(ui)
	if not on.layout or not on.lines then
		return
	end
	local layout, state, side = on.layout, on.reel, on.side
	local size, owner = state.size, state.owner
	if on.all then
		for row = 0, layout.rows - 1 do
			ui.canvas(on.lines[row], board.row(owner, size, layout, row, side))
		end
	else
		for row in on.dirty do
			ui.canvas(on.lines[row], board.row(owner, size, layout, row, side))
		end
	end
	on.all = false
	table.clear(on.dirty)
end

local function seek(frame)
	on.at = math.clamp(frame, 0, on.film.last)
	reel.seek(on.reel, math.floor(on.at), function(first, last)
		if first == true then
			on.all = true
		elseif on.layout then
			local columns = on.layout.columns
			for row = (first - 1) // columns, (last - 1) // columns do
				on.dirty[row] = true
			end
		end
	end)
end

local function start_clock(ui, redraw)
	stop_clock(ui)
	local every = if on.calm then CALM else SMOOTH
	local length = math.clamp(on.film.last / 30, SHORTEST, LONGEST) * 1000
	local this, ticks, waited = on, 0, 0
	on.clock = ui.every(every, function(ui)
		if on ~= this then
			return
		end
		if on.at >= on.film.last then
			-- Let the end sink in before the result comes up.
			waited += every
			if waited >= BEAT then
				stop_clock(ui)
				on.playing = false
				on.stage = "result"
				redraw(ui)
			end
			return
		end
		seek(on.at + on.film.last * every / length * on.speed)
		paint(ui)
		-- The words need not change with every picture.
		ticks += 1
		if ticks % 4 == 0 or on.at >= on.film.last then
			redraw(ui)
		end
	end)
end

-- Takes the newest model; a new film starts from its beginning.
function player.update(ui, model, redraw)
	if on and on.visit == model.visit then
		if on.calm ~= model.calm then
			on.calm = model.calm
			if on.playing then
				start_clock(ui, redraw)
			end
		end
		return
	end
	player.close(ui)
	on = {
		visit = model.visit,
		film = model.film,
		side = model.view.side,
		calm = model.calm,
		reel = reel.new(model.film),
		stage = "match",
		playing = true,
		speed = 1,
		at = 0,
		dirty = {},
		all = true,
	}
	seek(0)
	start_clock(ui, redraw)
end

function player.toggle(ui, redraw)
	if not on or on.stage ~= "match" then
		return
	end
	on.playing = not on.playing
	if on.playing then
		if on.at >= on.film.last then
			seek(0)
			paint(ui)
		end
		start_clock(ui, redraw)
	else
		stop_clock(ui)
	end
	redraw(ui)
end

-- One frame on or back, with the match paused.
function player.nudge(ui, by, redraw)
	if on and on.stage == "match" then
		on.playing = false
		stop_clock(ui)
		seek(math.floor(on.at) + by)
		paint(ui)
		redraw(ui)
	end
end

local function comment(film, frame)
	local said = ""
	for _, line in film.story do
		if line[1] > frame then
			break
		end
		said = line[2]
	end
	return said
end

local function processes(n)
	return if n == 0 then "out of processes" elseif n == 1 then "1 process" else `{parts.number(n)} processes`
end

local function show_fighters(page)
	local film, side, frame = on.film, on.side, math.floor(on.at)
	if #film.fighters <= 2 then
		local versus = parts.el(page, "versus", "div", "sg-versus")
		-- The player stands on the left.
		local order = if side == 2 and #film.fighters == 2 then { 2, 1 } else { 1, 2 }
		for _, who in order do
			local star = film.fighters[who]
			if star then
				local corner = parts.el(versus, who, "div", "")
				parts.el(corner, "name", "h1", `sg-h1 sg-c{board.look(who, side)}`, star.name)
				local whose = if star.player then star.player elseif who == side then "you" else "rival"
				parts.el(corner, "state", "p", "sg-dim", `{whose}, {processes(reel.processes(on.reel, who, frame))}`)
			end
		end
		return
	end
	local crowd = parts.el(page, "crowd", "div", "sg-crowd")
	for who, star in film.fighters do
		local left = reel.processes(on.reel, who, frame)
		local corner = parts.el(crowd, who, "div", if left == 0 then "sg-dead" else "")
		parts.el(corner, "name", "p", `sg-star sg-c{board.look(who, side)}`, star.name)
		parts.el(corner, "state", "p", "sg-dim", if left == 0 then "out" else processes(left))
	end
end

local function show_match(page, model, size, redraw)
	local film = on.film
	show_fighters(page)

	local narrow = size.width < 560
	local wide, high = size.width, math.max(160, size.height - (if narrow then 400 else 330))
	if on.wide ~= wide or on.high ~= high then
		on.wide, on.high = wide, high
		on.layout = board.layout(on.reel.size, wide, high)
		on.lines = {}
		on.all = true
	end
	local memory = kit.el(page, "board", "div", {
		class = "sg-board",
		role = "img",
		["aria-label"] = "Memory, coloured by the warrior that last wrote each cell",
	})
	for row = 0, on.layout.rows - 1 do
		on.lines[row] = parts.el(memory, `{on.layout.tall}.{row}`, "div", `sg-line sg-t{on.layout.tall}`).key
	end

	local frame = math.floor(on.at)
	kit.el(page, "say", "p", { class = "sg-say", ["aria-live"] = "polite", text = comment(film, frame) })

	local bar = parts.el(page, "controls", "div", "sg-bar")
	if not narrow then
		parts.act(bar, "play", if on.playing then "Pause" else "Play", function(ui)
			player.toggle(ui, redraw)
		end, "sg-go")
	end
	kit.slider(bar, "scrub", { class = "sg-scrub" }, frame, {
		min = 0,
		max = film.last,
		step = 1,
		label = "Match position",
		width = if narrow then wide else wide - 310,
	}, function(ui, value)
		on.playing = false
		stop_clock(ui)
		seek(value)
		paint(ui)
		redraw(ui)
	end)
	if narrow then
		parts.act(bar, "play", if on.playing then "Pause" else "Play", function(ui)
			player.toggle(ui, redraw)
		end, "sg-go")
	end
	parts.el(bar, "turn", "span", "sg-turn", `turn {parts.number(math.min(frame * film.step, film.turns))}`)
	parts.act(bar, "speed", `{on.speed}×`, function(ui)
		on.speed = SPEEDS[on.speed]
		redraw(ui)
	end)
	parts.act(bar, "end", "Result", function(ui)
		stop_clock(ui)
		on.playing = false
		on.stage = "result"
		redraw(ui)
	end)
	if model.view.facts then
		parts.el(page, "facts", "p", "sg-dim", model.view.facts)
	end
end

-- Draws the whole match as one picture, a few strips at a time: Tern stops a pane that takes too long.
local function draw_picture(ui, this)
	local picture = this.film.picture
	if not this.rows then
		this.rows = reel.picture(this.film)
	else
		local scale = this.picture_wide / picture.columns
		local tall, each = this.strip.tall, this.strip.each
		for _ = 1, 2 do
			local strip = this.drawn
			local key = this.strips[strip]
			if not key then
				return
			end
			local items = {}
			for i = 0, each - 1 do
				for _, run in this.rows[strip * each + i + 1] or {} do
					local mine = run[3] == this.side
					items[#items + 1] = {
						"rect",
						run[1] * scale,
						i * tall + (if mine then 0 else tall // 4),
						math.max(1, run[2] * scale),
						if mine then tall else math.max(1, tall // 2),
						fill = board.ink(run[3], this.side),
					}
				end
			end
			ui.canvas(key, items)
			this.drawn += 1
		end
	end
	ui.after(1, function(ui)
		if on == this and this.stage == "result" then
			draw_picture(ui, this)
		end
	end)
end

local function show_result(page, model, size, redraw)
	local film = on.film
	local view = model.view
	local winner = if film.winner then film.winner + 1 else nil
	parts.heading(page, film.headline, if winner then `sg-c{board.look(winner, on.side)}` else "")
	parts.el(page, "reason", "p", "", film.reason)
	if view.score then
		parts.el(page, "score", "p", "sg-dim", view.score)
	end

	local axis = parts.el(page, "axis", "div", "sg-axis")
	parts.el(axis, "from", "span", "", "address 0")
	parts.el(axis, "time", "span", "", "time runs down")
	parts.el(axis, "to", "span", "", tostring(film.rules.core_size - 1))
	local rows = film.picture.rows
	if not on.strip then
		on.strip = if rows > 50 then { tall = PICTURE_HEIGHT // 200, each = 10 } else { tall = 8, each = 1 }
	end
	local strip = on.strip
	local sheet = kit.el(page, "picture", "div", {
		class = "sg-board",
		role = "img",
		["aria-label"] = "The whole match: memory from left to right, time from top to bottom",
	})
	local strips = {}
	for i = 0, math.ceil(rows / strip.each) - 1 do
		strips[i] = parts.el(sheet, i, "div", `sg-line sg-t{strip.tall * strip.each}`).key
	end
	on.strips = strips
	if on.picture_wide ~= size.width then
		on.picture_wide = size.width
		on.drawn = 0
		on.redraw_picture = true
	end

	local bar = parts.el(page, "controls", "div", "sg-bar")
	if view.agent then
		parts.button(bar, "tell", "Tell my agent", "tell", "", "sg-go")
	end
	parts.act(bar, "again", "Watch again", function(ui)
		on.stage = "match"
		on.playing = true
		on.picture_wide = nil
		on.wide = nil
		seek(0)
		on.all = true
		redraw(ui)
		start_clock(ui, redraw)
	end, if view.agent then "" else "sg-go")
	parts.button(bar, "save", "Save picture", "picture", "")
end

function player.render(page, model, size, redraw)
	if on.stage == "result" then
		show_result(page, model, size, redraw)
	else
		show_match(page, model, size, redraw)
	end
	parts.notes(page, model)
end

-- Draws what `render` made room for.
function player.rendered(ui)
	if on.stage == "match" then
		paint(ui)
	elseif on.redraw_picture then
		on.redraw_picture = false
		draw_picture(ui, on)
	end
end

return player
