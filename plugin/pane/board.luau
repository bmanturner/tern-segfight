-- Draws the memory as a city, all of it, in the player's theme. A tower is a few cells in a row. It
-- stands in the colour of the warrior that wrote there last, and is high and bright when that was
-- just now. Streets run on past the edges: the memory is a ring.

local board = {}

-- The place a fighter's look comes from: the player always has the first.
function board.look(who, side)
	if who == side then
		return 1
	end
	return if who < side then who + 1 else who
end

function board.ink(who, side)
	local look = board.look(who, side)
	return if look == 1 then "--sg-you" else `--sg-f{look}`
end

local CAMERA = -0.5 -- the horizon, in parts of the height: above the picture, so that no cell hides
local FADE = 45 -- frames until a write has mostly faded
local WIDE, DEEP = 0.4, 0.74
-- Tern 1.0.3 reads a path's numbers as hundredths of a pixel, unlike a rectangle's. Not documented.
local PATH_UNIT = 100

function board.layout(size, width, height)
	local columns = math.clamp(width // 27, 12, 36)
	local rows = math.clamp(math.floor(height / width * columns * 1.25), 6, 24)
	local per = math.ceil(size / (columns * rows))
	-- Small memories get fewer, not emptier, streets.
	columns = math.min(columns, math.ceil(math.sqrt(size / per * columns / rows)))
	rows = math.ceil(size / per / columns)
	return { size = size, width = width, height = height, columns = columns, rows = rows, per = per }
end

-- `written` says in which frame a cell was last written.
function board.draw(layout, owner, written, frame, side)
	local width, height = layout.width, layout.height
	local columns, rows, per, size = layout.columns, layout.rows, layout.per, layout.size
	local near = rows * 1.05
	local focus = width * near / columns
	local horizon = height * CAMERA
	local drop = (height * 1.02 - horizon) * near -- from the horizon to the street, times z
	local middle = width / 2
	local items = {}
	local floor, exp = math.floor, math.exp
	-- What the towers of one street look like: found once, drawn as often as the street repeats.
	local looks, levels, tall = {}, {}, {}
	for row = rows - 1, 0, -1 do
		for column = 0, columns - 1 do
			local first = (row * columns + column) * per + 1
			local who, newest = 0, -1e9
			for cell = first, math.min(size, first + per - 1) do
				local there = owner[cell] or 0
				if there > 0 and (written[cell] or -1e9) >= newest then
					who, newest = there, written[cell] or -1e9
				end
			end
			local age = frame - newest
			local live = if who > 0 then exp(-age / FADE) * math.min(1, (age + 1) / 3) else 0
			looks[column] = if first > size then -1 elseif who > 0 then board.look(who, side) else 0
			levels[column] = if live > 0.55 then 3 elseif live > 0.15 then 2 else 1
			tall[column] = if who > 0 then 0.25 + 2.7 * live else 0.07
		end

		local z = near + row
		local back = z + DEEP
		local front_scale, back_scale = focus / z, focus / back
		local ground, ground_back = floor(horizon + drop / z), floor(horizon + drop / back)
		local half = math.ceil(middle / front_scale) + 1
		local sides, tops, fronts = {}, {}, {}
		local function add(group, look, level, path)
			local key = look * 4 + level
			group[key] = (group[key] or "") .. path
		end
		-- From the edges to the middle, as nearer the middle stands in front.
		for step = half, 0, -1 do
			for sign = -1, 1, 2 do
				if step == 0 and sign == 1 then
					continue
				end
				local at = step * sign
				local column = (at + columns // 2) % columns
				local look = looks[column]
				if look < 0 then
					continue
				end
				local level, up = levels[column], tall[column]
				-- Every second warrior's towers taper: colour is not the only difference.
				local thin = if look > 0 and look % 2 == 0 then WIDE * math.max(0.5, 1 - up * 0.25) else WIDE
				local x0, x1 = floor(middle + (at - WIDE) * front_scale), floor(middle + (at + WIDE) * front_scale)
				local t0, t1 = floor(middle + (at - thin) * front_scale), floor(middle + (at + thin) * front_scale)
				local b0, b1 = floor(middle + (at - thin) * back_scale), floor(middle + (at + thin) * back_scale)
				local roof = floor(ground - up * front_scale)
				local roof_back = floor(ground_back - up * back_scale)
				if look > 0 and at ~= 0 then
					local foot, head, behind, far
					if at > 0 then
						foot, head, behind, far = x0, t0, b0, floor(middle + (at - WIDE) * back_scale)
					else
						foot, head, behind, far = x1, t1, b1, floor(middle + (at + WIDE) * back_scale)
					end
					add(sides, look, 1, `M{foot} {ground}L{head} {roof}L{behind} {roof_back}L{far} {ground_back}Z`)
				end
				add(tops, look, level, `M{t0} {roof}H{t1}L{b1} {roof_back}H{b0}Z`)
				if look > 0 then
					add(fronts, look, level, `M{t0} {roof}H{t1}L{x1} {ground}H{x0}Z`)
				end
			end
		end
		for key, path in sides do
			items[#items + 1] = { "path", path, fill = `--sg-s{key // 4}` }
		end
		for key, path in tops do
			items[#items + 1] = { "path", path, fill = if key < 4 then "--sg-empty" else `--sg-r{key // 4}-{key % 4}` }
		end
		for key, path in fronts do
			items[#items + 1] = { "path", path, fill = `--sg-w{key // 4}-{key % 4}` }
		end
	end
	return { { "transform", { PATH_UNIT, 0, 0, PATH_UNIT, 0, 0 }, items } }
end

return board
