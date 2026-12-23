-- Reads a film: who owns which cell in each frame. The format is described in the helper's film.rs.

local reel = {}

local BASE, FIRST = 56, 35
local byte = string.byte
local FAR = 30 -- frames

local function number(text, at, digits)
	local value = 0
	for i = at, at + digits - 1 do
		value = value * BASE + byte(text, i) - FIRST
	end
	return value
end

function reel.new(film)
	local size = film.rules.core_size
	return {
		film = film,
		size = size,
		-- Cells count from 1 here, owners from 1, 0 is nobody.
		owner = table.create(size, 0),
		frame = -1,
	}
end

local function finish(self, frame)
	return number(self.film.ends, frame * 4 + 1, 4)
end

-- Paints the runs in `text` and reports each to `touched(first, last)`.
local function apply(owner, text, from, to, touched)
	for at = from, to, 5 do
		local a, b, c, d, e = byte(text, at, at + 4)
		local first = ((a - FIRST) * BASE + b - FIRST) * BASE + c - FIRST + 1
		local last = first + d - FIRST - 1
		local who = e - FIRST
		for cell = first, last do
			owner[cell] = who
		end
		if touched then
			touched(first, last)
		end
	end
end

-- Goes to a frame. `touched` hears which cells changed, or `true` when all may have.
function reel.seek(self, frame, touched)
	if frame == self.frame then
		return
	end
	local film = self.film
	-- The latest whole memory that helps. Going on a little is quicker without.
	local key
	for _, candidate in film.keys do
		if candidate.frame <= frame and (frame < self.frame or candidate.frame > self.frame + FAR) then
			key = candidate
		end
	end
	local hear = touched
	if key or frame < self.frame then
		table.clear(self.owner)
		for cell = 1, self.size do
			self.owner[cell] = 0
		end
		if key then
			apply(self.owner, key.cells, 1, #key.cells)
		end
		self.frame = if key then key.frame else -1
		touched(true)
		hear = nil
	end
	local from = if self.frame < 0 then 1 else finish(self, self.frame) + 1
	apply(self.owner, film.cells, from, finish(self, frame), hear)
	self.frame = frame
end

-- How many processes fighter `who` has in a frame.
function reel.processes(self, who, frame)
	return number(self.film.fighters[who].processes, frame * 3 + 1, 3)
end

-- The runs of the match's picture, row by row: { { first column, last column, owner }, … }.
function reel.picture(film)
	local picture = film.picture
	local rows = table.create(picture.rows)
	for row = 1, picture.rows do
		rows[row] = {}
	end
	local text, columns = picture.cells, picture.columns
	for at = 1, #text, 5 do
		local first, length, who = number(text, at, 3), number(text, at + 3, 1), number(text, at + 4, 1)
		-- A run may go on into the next rows.
		while length > 0 do
			local row, column = first // columns, first % columns
			local part = math.min(length, columns - column)
			table.insert(rows[row + 1], { column, part, who })
			first += part
			length -= part
		end
	end
	return rows
end

return reel
