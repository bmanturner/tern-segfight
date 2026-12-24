-- Draws the memory as a city, from any pose of camera.luau, or as a flat map; in the player's theme. A tower is a few cells in a row. It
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

-- How fresh a write is: 1 just now, 0 long ago.
local function fresh(age)
	return math.exp(-age / FADE) * math.min(1, (age + 1) / 3)
end

local function shade(live)
	return if live > 0.55 then 3 elseif live > 0.15 then 2 else 1
end

-- Paths by colour: Tern draws one long path faster than many short ones.
local function add(group, look, level, path)
	local key = look * 4 + level
	local list = group[key]
	if list then
		list[#list + 1] = path
	else
		group[key] = { path }
	end
end

-- In how many pieces a tower stands close up: each about five pixels wide, or one cell.
local function pieces(layout)
	return math.clamp(layout.width // (layout.columns * 5), 1, layout.per)
end

-- `written` says in which frame a cell was last written.
function board.draw(layout, pose, owner, written, frame, side)
	local width, height = layout.width, layout.height
	local columns, rows, per, size = layout.columns, layout.rows, layout.per, layout.size
	local split = if pose.split > 0.5 then pieces(layout) else 1
	local unit = if pose.whole then PATH_UNIT else PATH_UNIT / 10
	local fine = PATH_UNIT / unit
	local near = pose.count * pose.lean
	local focus = width * near / columns * fine
	-- Where the ground meets the horizon follows from where the first and the last street stand.
	local ratio = pose.lean / (pose.lean + 1)
	local horizon = (pose.top - pose.front * ratio) / (1 - ratio) * height * fine
	local drop = (height * fine * pose.front - horizon) * near -- from the horizon to the street, times z
	local middle = width / 2 * fine
	local items = {}
	local floor = math.floor
	-- Pieces of a tower stand closer together than towers.
	local half = (if split > 1 then 0.44 else WIDE) / split
	local center = (split - 1) // 2
	-- What the towers of one street look like: found once, drawn as often as the street repeats.
	local looks, levels, tall = {}, {}, {}
	local front = floor(pose.first)
	for row = math.ceil(pose.first + pose.count) - 1, if pose.apron > 0 then front - 1 else front, -1 do
		local start = row % rows * columns * per
		for column = 0, columns * split - 1 do
			local tower, piece = start + column // split * per, column % split
			local first, last = tower + piece * per // split + 1, tower + (piece + 1) * per // split
			local who, newest = 0, -1e9
			for cell = first, math.min(size, last) do
				local there = owner[cell] or 0
				if there > 0 and (written[cell] or -1e9) >= newest then
					who, newest = there, written[cell] or -1e9
				end
			end
			local live = if who > 0 then fresh(frame - newest) else 0
			looks[column] = if first > size then -1 elseif who > 0 then board.look(who, side) else 0
			levels[column] = shade(live)
			tall[column] = if who > 0 then 0.25 + 2.7 * live else 0.07
		end

		local z = near + row - pose.first
		local back = z + DEEP
		local front_scale, back_scale = focus / z, focus / back
		local ground, ground_back = floor(horizon + drop / z), floor(horizon + drop / back)
		-- A street that the camera has passed sinks.
		local rise = pose.rise * (1 - (1 - pose.apron) * math.clamp(pose.first - row, 0, 1))
		local edge = (math.ceil(middle / front_scale) + 1) * split
		local sides, tops, fronts = {}, {}, {}
		-- From the edges to the middle, as nearer the middle stands in front.
		for step = edge, 0, -1 do
			for sign = -1, 1, 2 do
				if step == 0 and sign == 1 then
					continue
				end
				local place = center + step * sign
				local column = (place + columns // 2 * split) % (columns * split)
				local look = looks[column]
				if look < 0 then
					continue
				end
				local at = (place + 0.5) / split - 0.5
				local level, up = levels[column], tall[column]
				-- Every second warrior's towers taper: colour is not the only difference.
				local thin = if look > 0 and look % 2 == 0 then half * math.max(0.5, 1 - up * 0.25) else half
				up *= rise
				local x0, x1 = floor(middle + (at - half) * front_scale), floor(middle + (at + half) * front_scale)
				local t0, t1 = floor(middle + (at - thin) * front_scale), floor(middle + (at + thin) * front_scale)
				local b0, b1 = floor(middle + (at - thin) * back_scale), floor(middle + (at + thin) * back_scale)
				local roof = floor(ground - up * front_scale)
				local roof_back = floor(ground_back - up * back_scale)
				if look > 0 and at ~= 0 then
					local foot, head, behind, far
					if at > 0 then
						foot, head, behind, far = x0, t0, b0, floor(middle + (at - half) * back_scale)
					else
						foot, head, behind, far = x1, t1, b1, floor(middle + (at + half) * back_scale)
					end
					add(sides, look, 1, `M{foot} {ground}L{head} {roof}L{behind} {roof_back}L{far} {ground_back}Z`)
				end
				add(tops, look, level, `M{t0} {roof}H{t1}L{b1} {roof_back}H{b0}Z`)
				if look > 0 then
					add(fronts, look, level, `M{t0} {roof}H{t1}L{x1} {ground}H{x0}Z`)
				end
			end
		end
		for key, paths in sides do
			items[#items + 1] = { "path", table.concat(paths), fill = `--sg-s{key // 4}` }
		end
		for key, paths in tops do
			items[#items + 1] = { "path", table.concat(paths), fill = if key < 4 then "--sg-empty" else `--sg-r{key // 4}-{key % 4}` }
		end
		for key, paths in fronts do
			items[#items + 1] = { "path", table.concat(paths), fill = `--sg-w{key // 4}-{key % 4}` }
		end
	end
	return { { "transform", { unit, 0, 0, unit, 0, 0 }, items } }
end

-- Every cell, flat, in the city's own streets with the first in front. Cells of one look make a bar.
-- The player's bars fill the street, a rival's take half of it: colour is not the only difference.
function board.map(layout, owner, written, frame, side)
	local width, height, size = layout.width, layout.height, layout.size
	local street = layout.columns * layout.per
	-- A cell is at least this wide: in a narrow pane a street goes on in the next line.
	street = math.ceil(street / math.ceil(street * 2.4 / width))
	local rows = math.ceil(size / street)
	local fine, floor = 10, math.floor
	local wide, high = width / street * fine, height / rows * fine
	local gap = if high >= 4 * fine then fine else 0
	local bars = {}
	for row = 0, rows - 1 do
		local top = (rows - 1 - row) * high
		local tall = high - gap
		local look, level, from = -1, 0, 0
		for column = 0, street do
			local cell = row * street + column + 1
			local new_look, new_level = -1, 0
			if column < street and cell <= size then
				local who = owner[cell] or 0
				new_look, new_level = 0, 1
				if who > 0 then
					new_look, new_level = board.look(who, side), shade(fresh(frame - (written[cell] or -1e9)))
				end
			end
			if new_look ~= look or new_level ~= level then
				if look >= 0 then
					local inset = if look > 0 and look % 2 == 0 then tall / 4 else 0
					local x0, x1 = floor(from * wide), floor(column * wide)
					local y0, y1 = floor(top + inset), floor(top + tall - inset)
					add(bars, look, level, `M{x0} {y0}H{x1}V{y1}H{x0}Z`)
				end
				look, level, from = new_look, new_level, column
			end
		end
	end
	local items = {}
	for key, paths in bars do
		items[#items + 1] = { "path", table.concat(paths), fill = if key < 4 then "--sg-empty" else `--sg-w{key // 4}-{key % 4}` }
	end
	if wide >= 4 * fine then
		-- Lines between the cells, where there is room for them.
		local lines, down = {}, floor(rows * high)
		for column = 1, street - 1 do
			local x = floor(column * wide)
			lines[column] = `M{x} 0H{x + fine}V{down}H{x}Z`
		end
		items[#items + 1] = { "path", table.concat(lines), fill = "--bg-1" }
	end
	return { { "transform", { PATH_UNIT / fine, 0, 0, PATH_UNIT / fine, 0, 0 }, items } }
end

return board
