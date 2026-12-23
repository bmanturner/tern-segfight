-- Draws the memory: one canvas per row, and in it one rectangle per run of cells of one owner. Only
-- rows that changed are drawn again.

local board = {}

-- How each fighter's cells look, so that colour is not the only difference: the part of the row's
-- height they fill, from where to where. The player comes first.
local SHAPES = {
	{ 0, 1 },
	{ 0.3, 0.7 },
	{ 0, 0.45 },
	{ 0.55, 1 },
	{ 0.15, 0.85 },
	{ 0.4, 0.6 },
	{ 0, 0.3 },
	{ 0.7, 1 },
	{ 0.2, 0.55 },
	{ 0.45, 0.8 },
}
local INKS = { "--sg-you" }
for i = 2, 10 do
	INKS[i] = `--sg-f{i}`
end

-- The place a fighter's look comes from: the player always has the first.
function board.look(who, side)
	if who == side then
		return 1
	end
	return if who < side then who + 1 else who
end

function board.ink(who, side)
	return INKS[board.look(who, side)]
end

-- Row heights the style sheet knows.
local HEIGHTS = { 4, 5, 6, 7, 8, 10, 12, 16, 20, 24, 32, 40 }

-- Picks columns and row height so that `size` cells fill the width and stay within `height`.
function board.layout(size, width, height)
	local best
	for _, tall in HEIGHTS do
		-- Cells are about as wide as they are high. Whole twenties keep regular patterns regular.
		local columns = math.max(10, width // tall)
		if columns >= 20 then
			columns = columns // 20 * 20
		end
		columns = math.min(columns, size)
		local rows = math.ceil(size / columns)
		if not best or rows * tall <= height then
			best = { columns = columns, rows = rows, tall = tall, wide = width / columns }
		end
	end
	return best
end

-- The drawing of one row.
function board.row(owner, size, layout, row, side)
	local columns, wide, tall = layout.columns, layout.wide, layout.tall
	local gap = if wide >= 4 then 1 else 0
	local low = tall - (if tall >= 4 then 1 else 0)
	local items = {}
	local from = row * columns + 1
	local to = math.min(from + columns - 1, size)
	local cell = from
	while cell <= to do
		local who = owner[cell]
		local stop = cell
		while stop < to and owner[stop + 1] == who do
			stop += 1
		end
		if who > 0 then
			local look = board.look(who, side)
			local shape = SHAPES[look]
			local top = math.floor(shape[1] * low + 0.5)
			local bottom = math.max(top + 1, math.floor(shape[2] * low + 0.5))
			items[#items + 1] = {
				"rect",
				(cell - from) * wide,
				top,
				(stop - cell + 1) * wide - gap,
				bottom - top,
				fill = INKS[look],
			}
		end
		cell = stop + 1
	end
	return items
end

return board
