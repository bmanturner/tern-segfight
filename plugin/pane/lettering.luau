-- Draws words in the game's own letters, as paths for a canvas: Tern's panes cannot load a typeface.

local glyphs = require("glyphs")

local lettering = {}

-- In parts of a capital's height.
local LEADING, DESCENT = 1.3, 0.3
local SLICES = 16
-- Tern 1.0.3 reads a path's numbers as hundredths of a pixel. Not documented.
local PATH_UNIT = 100
-- Tern 1.0.3 stops a pane whose canvas has more transforms than this. Every letter and every slice is one.
local TRANSFORMS = 256
local DEPTH = 0.08 -- how much smaller the farthest slice is

local function measure(text)
	local wide = 0
	for i = 1, #text do
		local glyph = glyphs[text:sub(i, i)]
		if not glyph then
			return nil
		end
		wide += glyph[1]
	end
	return wide
end

-- Breaks between words, so that no line is wider than `room` units. Nil when one word is.
local function break_lines(text, room)
	local lines = {}
	local line = ""
	for word in text:gmatch("%S+") do
		local longer = if line == "" then word else `{line} {word}`
		if (measure(longer) or 0) <= room then
			line = longer
		elseif line == "" or measure(word) > room then
			return nil
		else
			table.insert(lines, line)
			line = word
		end
	end
	table.insert(lines, line)
	return lines
end

local function put(items, text, scale, x, y, ink)
	for i = 1, #text do
		local glyph = glyphs[text:sub(i, i)]
		if glyph[2] ~= "" then
			table.insert(items, { "transform", { scale * PATH_UNIT, 0, 0, scale * PATH_UNIT, x, y }, { { "path", glyph[2], fill = ink } } })
		end
		x += glyph[1] * scale
	end
	return x
end

-- `text` within `width`, its capitals at most `tall` high. `ink` is the front's colour; with `edge`
-- the letters stand out, their sides in that colour. Returns the drawing and its height in whole
-- fours, or nil when a letter is missing: then it has to be ordinary text.
function lettering.draw(text, width, tall, ink, edge, right)
	if not measure(text) or text == "" then
		return nil
	end
	local room = width / (if edge then 1.04 else 1)
	-- Somewhat smaller letters rather than a second line, a second line rather than small letters.
	local lines
	local alone = room / measure(text) * 100
	if alone >= tall * 0.62 then
		tall = math.min(tall, alone)
		lines = { text }
	else
		while true do
			lines = break_lines(text, room / tall * 100)
			if lines and #lines <= 2 then
				break
			elseif tall <= 12 then
				return nil
			end
			tall -= 2
		end
	end
	local scale = tall / 100
	local high = tall * (1 + LEADING * (#lines - 1) + DESCENT)
	local top = if edge then tall * 0.04 else 0
	local function lay(into, colour)
		for i, line in lines do
			local x = if right then width - measure(line) * scale - (if edge then width * 0.01 else 0) else 0
			put(into, line, scale, x, top + (i - 1) * tall * LEADING, colour)
		end
	end
	local items = {}
	if edge then
		-- Every slice is a little nearer than the last; they all make for one point.
		local far_x, far_y = if right then 0 else width, high * 0.35
		far_x = if #lines == 1 and measure(text) * scale > width * 0.75 then width / 2 else far_x
		local letters = #text:gsub(" ", "")
		local slices = math.clamp((TRANSFORMS - letters) // (letters + 1), 0, SLICES)
		for slice = 0, slices - 1 do
			local s = 1 - DEPTH * tall / math.max(tall, 60) * (1 - slice / slices)
			-- Short words must not lean over far.
			local lean = math.min(1, tall * 0.35 / math.max(1, width * (1 - s)))
			s = 1 - (1 - s) * lean
			local layer = {}
			lay(layer, edge)
			table.insert(items, { "transform", { s, 0, 0, s, far_x * (1 - s), far_y * (1 - s) }, layer })
		end
	end
	lay(items, ink)
	return items, math.ceil((high + top) / 4) * 4
end

-- One frame of a line that runs along and waves. `moved` is how far it has come.
local WAVE = 0.32
function lettering.scroll(text, width, tall, ink, moved, time)
	text ..= "   /   "
	local scale = tall / 100
	local whole = measure(text) * scale
	local items = {}
	local x = -(moved % whole)
	while x < width do
		for i = 1, #text do
			local glyph = glyphs[text:sub(i, i)]
			local wide = glyph[1] * scale
			if x > -wide and x < width and glyph[2] ~= "" then
				local y = tall * (0.6 + WAVE * math.sin(x / (tall * 2.4) + time))
				table.insert(items, { "transform", { scale * PATH_UNIT, 0, 0, scale * PATH_UNIT, x, y }, { { "path", glyph[2], fill = ink } } })
			end
			x += wide
		end
	end
	return items
end

return lettering
