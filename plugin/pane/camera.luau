-- Where the match is seen from. A pose is a few numbers that `board.draw` understands, so the way
-- from any pose to any other is a blend of both.
--   first, count   the street in front, and how many there are up to `top`; fractions allowed
--   lean           the distance to the first street, in `count`s: more looks flatter
--   front, top     where the first and the last street stand, in parts of the height
--   rise           how high towers are, 1 as in the city
--   apron          how high towers in front of the first street are, in parts of their height
--   split          above a half, towers stand in pieces
--   whole          whole pixels, for a pose at rest

local camera = {}

local FRONT = 1.02 -- a little below the picture

-- All of memory: the city as the match starts with it.
function camera.city(layout)
	return { first = 0, count = layout.rows, lean = 1.05, front = FRONT, top = 0.2785, rise = 1, apron = 0, split = 0, whole = true }
end

-- The city from high above. The map takes over from here.
function camera.above(layout)
	return { first = 0, count = layout.rows, lean = 8, front = 1, top = 0, rise = 0, apron = 0, split = 0 }
end

-- How many streets a close shot is about: a quarter of memory.
local function near(layout)
	return math.max(2, math.ceil(layout.rows / 4))
end

-- Down at the quarter of memory that starts at `place`, in parts of memory.
function camera.close(layout, place)
	local streets = near(layout)
	local quarter = layout.size / (layout.columns * layout.per)
	local lean, count = 1.5, streets * 1.6
	-- The front street is this high on the screen, and its highest tower as well.
	local street = FRONT * (lean + 1) * layout.height / (lean * count)
	return {
		first = (place * quarter - (streets - quarter / 4) / 2) % layout.rows,
		count = count,
		lean = lean,
		front = FRONT,
		top = 0,
		rise = math.min(1.4, street / 2.95 * layout.columns / layout.width),
		apron = 1,
		split = 1,
	}
end

function camera.mix(a, b, part, rows)
	if part >= 1 then
		return b
	end
	local function between(name)
		return a[name] + (b[name] - a[name]) * part
	end
	-- Memory is a ring: take the short way round.
	local way = (b.first - a.first + rows / 2) % rows - rows / 2
	return {
		first = a.first + way * part,
		count = between("count"),
		lean = between("lean"),
		front = between("front"),
		top = between("top"),
		rise = between("rise"),
		apron = between("apron"),
		split = between("split"),
	}
end

function camera.ease(part)
	return part * part * (3 - 2 * part)
end

-- Follow: a plan of shots, made before the match plays. Chasing the fight as it happens jumps about.

local SLOTS, VIEW = 32, 8 -- memory in parts, and how many a close shot shows
local CHUNK = 0.5 -- seconds, the plan's grain
local SHORTEST, ENDS = 6, 4 -- chunks: a shot, and the whole city at either end
local CUT = 2 -- what a close shot must be worth more than the whole city, in seconds
local NEAR, IDLE = 1.45, 0.9 -- a second of all the fighting close up; one with none
local CLAIM = 0.1 -- an empty cell taken, against 1 for a rival's
local SPEEDS = { 0, -0.08, -0.06, -0.04, -0.03, -0.02, -0.015, -0.01, 0.01, 0.015, 0.02, 0.03, 0.04, 0.06, 0.08 } -- rings a second
local GLIDE = 0.6 -- seconds from shot to shot
local BASE, FIRST = 56, 35 -- see reel.luau

-- Memories too small to have a quarter worth going to.
function camera.follows(size)
	return size > 200
end

-- Where cells change hands, by chunk and slot. `seconds` is how long the film will take.
function camera.count(film, seconds)
	local byte = string.byte
	local size, cells, ends = film.rules.core_size, film.cells, film.ends
	local frames = math.max(1, math.floor(CHUNK * film.last / seconds + 0.5))
	local owner, action = table.create(size, 0), {}
	local from = 1
	for frame = 0, film.last do
		local to = 0
		for i = frame * 4 + 1, frame * 4 + 4 do
			to = to * BASE + byte(ends, i) - FIRST
		end
		local chunk = frame // frames + 1
		local row = action[chunk]
		if not row then
			row = table.create(SLOTS, 0)
			action[chunk] = row
		end
		for at = from, to, 5 do
			local a, b, c, length, who = byte(cells, at, at + 4)
			local first = ((a - FIRST) * BASE + b - FIRST) * BASE + c - FIRST
			who -= FIRST
			for cell = first + 1, first + length - FIRST do
				local was = owner[cell]
				owner[cell] = who
				-- Moving in, in the first frame, is not a fight.
				if frame > 0 then
					row[(cell - 1) * SLOTS // size + 1] += if was ~= 0 then 1 else CLAIM
				end
			end
		end
		from = to + 1
	end
	return { action = action, frames = frames, rate = film.last / seconds }
end

-- Picks the shots that together show the most. `still`: the camera stands during a shot. This is the
-- longest sum in the pane, so it comes as a function to call until it returns the plan: about eighty times.
function camera.planner(counted, still)
	local action, frames, rate = counted.action, counted.frames, counted.rate
	local seconds, chunks = frames / rate, #action
	local speeds = if still then { 0 } else SPEEDS
	local totals = {}
	for t, here in action do
		totals[t] = 0
		for i = 1, SLOTS do
			totals[t] += here[i]
		end
	end

	-- What every possible close shot is worth up to each chunk: one that is at slot `x` when the film
	-- starts and moves at `speed`, whether it is on show or not.
	local worth, shots = {}, {}
	local function weigh(speed)
		for x = 0, SLOTS - 1 do
			local sum, row = 0, table.create(chunks + 1, 0)
			for t = 1, chunks do
				if t <= ENDS or t > chunks - ENDS then
					sum -= 99
				elseif totals[t] < 1 then
					sum += IDLE * seconds
				else
					local start, seen = x + math.floor(speed * seconds * (t - 1) * SLOTS + 0.5), 0
					for i = 0, VIEW - 1 do
						seen += action[t][(start + i) % SLOTS + 1]
					end
					sum += NEAR * seen / totals[t] * seconds
				end
				row[t + 1] = sum
			end
			table.insert(worth, row)
			table.insert(shots, { x = x / SLOTS, speed = speed / rate })
		end
	end

	-- The best way to the end of a chunk, from the best ways to those before.
	local best, back = { 0 }, {}
	local function reach(to)
		best[to + 1] = -math.huge
		for from = 0, to - 1 do
			if to - from >= SHORTEST or from == 0 or to == chunks then
				local gain, which = (to - from) * seconds, 0
				for k, row in worth do
					local close = row[to + 1] - row[from + 1] - CUT
					if close > gain then
						gain, which = close, k
					end
				end
				if best[from + 1] + gain > best[to + 1] + 1e-9 then
					best[to + 1] = best[from + 1] + gain
					back[to] = { from, which }
				end
			end
		end
	end

	local step = 0
	return function()
		step += 1
		if step <= #speeds then
			weigh(speeds[step])
			return nil
		elseif step <= #speeds + chunks then
			reach(step - #speeds)
			return nil
		end
		local list, to = {}, chunks
		while to > 0 do
			local from, which = back[to][1], back[to][2]
			-- `close` is nil for the whole city.
			table.insert(list, 1, { from = from * frames, close = shots[which] })
			to = from
		end
		return { shots = list, glide = if still then 0 else GLIDE * rate }
	end
end

local function shot_at(plan, frame)
	local at = 1
	while plan.shots[at + 1] and plan.shots[at + 1].from <= frame do
		at += 1
	end
	return at
end

-- The pose for a frame. It depends on nothing else, so going back shows the same picture.
function camera.follow(plan, layout, frame)
	local function pose(shot, frame)
		local close = shot.close
		return if close then camera.close(layout, close.x + close.speed * frame) else camera.city(layout)
	end
	local at = shot_at(plan, frame)
	local shot, before = plan.shots[at], plan.shots[at - 1]
	local now = pose(shot, frame)
	local gone = frame - shot.from
	if before and gone < plan.glide then
		return camera.mix(pose(before, shot.from), now, camera.ease(gone / plan.glide), layout.rows)
	end
	return now
end

-- Whether the camera is close in a frame, and whether it will be later.
function camera.outlook(plan, frame)
	local at = shot_at(plan, frame)
	local later = false
	for i = at + 1, #plan.shots do
		later = later or plan.shots[i].close ~= nil
	end
	return plan.shots[at].close ~= nil, later
end

return camera
