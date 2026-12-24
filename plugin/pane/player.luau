-- Plays a match in the pane, and shows how it ended. All of it happens here; the host half only
-- hands over the film.

local board = require("board")
local camera = require("camera")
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
local GLIDE = 500 -- milliseconds from one view to another
local NARROW = 560
local VIEWS = { "city", "map", "follow" }
local NAMES = { city = "City", map = "Map", follow = "Follow" }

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

local function stop_glide(ui)
	if on and on.glide then
		ui.cancel(on.glide.clock)
		on.glide = nil
	end
end

-- How long the film lasts at normal speed, in seconds.
local function length()
	return math.clamp(on.film.last / 30, SHORTEST, LONGEST)
end

function player.close(ui)
	stop_clock(ui)
	stop_glide(ui)
	on = nil
end

-- Whether there is room for a view, and sense in it.
local function offered(name)
	return name ~= "follow" or on.room >= NARROW and camera.follows(on.reel.size)
end

local function looking()
	return if offered(on.view) then on.view else "city"
end

-- Follow's plan for how the film plays now; nil while it is in the making.
local function plan()
	return on.plans[`{on.speed}{on.calm}`]
end

-- Tern stops a pane that takes too long, so this goes on for a few turns.
local PLAN_STEPS = 10
local function make_plan(ui, redraw)
	local this, key, calm = on, `{on.speed}{on.calm}`, on.calm
	if looking() ~= "follow" or on.plans[key] or on.planning then
		return
	end
	on.planning = true
	local seconds = length() / on.speed
	local step
	local function go_on(ui)
		if on ~= this then
			return
		end
		local shots
		if step then
			for _ = 1, PLAN_STEPS do
				shots = shots or step()
			end
		else
			step = camera.planner(camera.count(this.film, seconds), calm)
		end
		if not shots then
			ui.after(1, go_on)
			return
		end
		this.planning = false
		player.glide(ui, function()
			this.plans[key] = shots
		end)
		redraw(ui)
		-- The speed may have changed meanwhile.
		make_plan(ui, redraw)
	end
	ui.after(1, go_on)
end

local function pose()
	local view, shots = looking(), plan()
	local now = if view == "map"
		then camera.above(on.layout)
		elseif view == "follow" and shots then camera.follow(shots, on.layout, math.floor(on.at))
		else camera.city(on.layout)
	local glide = on.glide
	return if glide then camera.mix(glide.from, now, camera.ease(glide.part), on.layout.rows) else now
end

local function paint(ui)
	if on.layout and on.city then
		local frame = math.floor(on.at)
		ui.canvas(
			on.city,
			if looking() == "map" and not on.glide
				then board.map(on.layout, on.reel.owner, on.written, frame, on.side)
				else board.draw(on.layout, pose(), on.reel.owner, on.written, frame, on.side)
		)
	end
end

-- Moves the camera from where it is to where it belongs after `change`. When calm, it is there at once.
function player.glide(ui, change)
	local from = if on.layout and on.stage == "match" and not on.calm then pose() else nil
	stop_glide(ui)
	change()
	if not from then
		return
	end
	local this = on
	local glide = { from = from, part = 0 }
	on.glide = glide
	glide.clock = ui.every(SMOOTH, function(ui)
		if on ~= this or on.glide ~= glide then
			return
		end
		glide.part += SMOOTH / GLIDE
		if glide.part >= 1 then
			stop_glide(ui)
		end
		-- A playing match paints anyway.
		if not on.playing and on.stage == "match" then
			paint(ui)
		end
	end)
end

-- Frames to look back over after a jump, so that the latest writes still stand high.
local LOOK_BACK, STRIDE = 60, 6

local function seek(frame)
	on.at = math.clamp(frame, 0, on.film.last)
	local target = math.floor(on.at)
	local function go(to)
		reel.seek(on.reel, to, function(first, last)
			if first == true then
				table.clear(on.written)
			else
				for cell = first, last do
					on.written[cell] = to
				end
			end
		end)
	end
	if target < on.reel.frame or target > on.reel.frame + LOOK_BACK then
		for to = math.max(0, target - LOOK_BACK), target - 1, STRIDE do
			go(to)
		end
	end
	go(target)
end

local function start_clock(ui, redraw)
	stop_clock(ui)
	local every = if on.calm then CALM else SMOOTH
	local length = length() * 1000
	local this, ticks, waited = on, 0, 0
	on.clock = ui.every(every, function(ui)
		if on ~= this then
			return
		end
		if on.at >= on.film.last then
			-- Let the end sink in before the result comes up.
			waited += every
			if on.glide then
				paint(ui)
			end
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
function player.update(ui, model, width, calm, redraw)
	if on and on.visit == model.visit then
		on.room = width
		if on.calm ~= calm then
			on.calm = calm
			if on.playing then
				start_clock(ui, redraw)
			end
		end
		if on.view ~= model.camera then
			player.glide(ui, function()
				on.view = model.camera
			end)
		end
		make_plan(ui, redraw)
		return
	end
	player.close(ui)
	on = {
		visit = model.visit,
		film = model.film,
		side = model.view.side,
		calm = calm,
		reel = reel.new(model.film),
		stage = "match",
		playing = true,
		speed = 1,
		at = 0,
		written = {},
		view = model.camera,
		plans = {},
		room = width,
	}
	seek(0)
	start_clock(ui, redraw)
	make_plan(ui, redraw)
end

-- The view after the one on show.
function player.next_view()
	if not on or on.stage ~= "match" then
		return nil
	end
	local at = table.find(VIEWS, looking()) :: number
	repeat
		at = at % #VIEWS + 1
	until offered(VIEWS[at])
	return VIEWS[at]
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
	local page_width = parts.width
	if #film.fighters <= 2 then
		local versus = parts.el(page, "versus", "div", "sg-versus")
		-- The player stands on the left.
		local order = if side == 2 and #film.fighters == 2 then { 2, 1 } else { 1, 2 }
		for _, who in order do
			local star = film.fighters[who]
			if star then
				local corner = parts.el(versus, who, "div", "")
				parts.words(corner, "name", star.name, board.look(who, side), {
					tag = "h1",
					width = (page_width - 20) // 2,
					tall = math.clamp(page_width * 0.045, 18, 44),
					right = who ~= order[1],
				})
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

-- Where the match is seen from, beside Back.
function player.views(bar)
	if on.stage ~= "match" then
		return
	end
	local note = ""
	local shots = plan()
	if looking() == "follow" and shots then
		local close, later = camera.outlook(shots, math.floor(on.at))
		note = if close
			then ""
			elseif later then "Staying wide for now"
			elseif on.speed == 4 then "Too fast to go close"
			else "Too spread out to go close"
	end
	parts.el(bar, "wide", "span", "sg-space sg-dim sg-right", note)
	local views = kit.el(bar, "views", "div", { class = "sg-views", role = "group", ["aria-label"] = "View" })
	for _, name in VIEWS do
		if offered(name) then
			parts.choice(views, name, NAMES[name], "camera", name, name == looking())
		end
	end
end

local function show_match(page, model, size, redraw)
	local film = on.film
	show_fighters(page)

	local narrow = size.width < NARROW
	local wide = size.width
	-- The style sheet knows heights in steps of twenty.
	local high = math.clamp((size.height - (if narrow then 400 else 330)) // 20 * 20, 160, 900)
	if not on.layout or on.wide ~= wide or on.high ~= high then
		on.wide, on.high = wide, high
		on.layout = board.layout(on.reel.size, wide, high)
	end
	on.city = kit.el(page, `board{high}`, "div", {
		class = `sg-city sg-y{high}`,
		role = "img",
		["aria-label"] = if looking() == "map"
			then "Memory as a map, in the colours of the warriors that last wrote there"
			else "Memory as a city, in the colours of the warriors that last wrote there",
	}).key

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
		width = if narrow then wide else wide - 352,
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
		player.glide(ui, function()
			on.speed = SPEEDS[on.speed]
		end)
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
	parts.heading(page, film.headline, if winner then board.look(winner, on.side) else nil)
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
		seek(0)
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
