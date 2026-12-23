--!strict
-- Turns numbers and results into the sentences players read.

local words = {}

-- 23159 as "23,159".
function words.number(n: number): string
	local digits = string.format("%d", n)
	local out = digits:reverse():gsub("(%d%d%d)", "%1,"):reverse()
	return (out:gsub("^,", ""):gsub("^%-,", "-"))
end

function words.count(n: number, one: string, many: string?): string
	return `{words.number(n)} {if n == 1 then one else many or one .. "s"}`
end

-- How long until a moment, in words.
function words.left(seconds: number): string
	if seconds <= 0 then
		return "any moment"
	elseif seconds < 3600 then
		return words.count(math.ceil(seconds / 60), "minute")
	elseif seconds < 2 * 86400 then
		return words.count(math.ceil(seconds / 3600), "hour")
	end
	return words.count(math.ceil(seconds / 86400), "day")
end

-- 1st, 2nd, 3rd, 11th.
function words.place(n: number): string
	local tens, ones = n % 100, n % 10
	local ending = "th"
	if tens < 11 or tens > 13 then
		ending = if ones == 1 then "st" elseif ones == 2 then "nd" elseif ones == 3 then "rd" else "th"
	end
	return words.number(n) .. ending
end

-- "a", "a and b", "a, b and c".
function words.list(items: { string }): string
	if #items < 2 then
		return items[1] or ""
	end
	return table.concat(items, ", ", 1, #items - 1) .. " and " .. items[#items]
end

-- What a ruleset is, in one line of facts.
function words.rules(rules: any): string
	local facts = {
		words.count(rules.core_size, "cell"),
		words.count(rules.max_length, "instruction"),
		words.count(rules.max_turns, "turn"),
	}
	if rules.fighters > 2 then
		table.insert(facts, `{rules.fighters} warriors at once`)
	end
	if rules.max_processes < rules.core_size and rules.max_processes < 8000 then
		table.insert(facts, words.count(rules.max_processes, "process", "processes"))
	end
	if rules.banned and #rules.banned > 0 then
		table.insert(facts, `{words.list(rules.banned)} banned`)
	end
	if rules.extensions then
		table.insert(facts, "SWP, JME and GRD allowed")
	end
	return table.concat(facts, ", ")
end

-- How a match ended for the warrior at `me`, counted from 1.
function words.result(names: { string }, winner: number?, deaths: { number }, me: number): string
	local others = {}
	for i, name in names do
		if i ~= me then
			table.insert(others, name)
		end
	end
	local rivals = if #others > 2 then `{#others} others` else words.list(others)
	if winner == me then
		return `beat {rivals}`
	elseif winner then
		return if #others > 1 then `lost, {names[winner]} won` else `lost to {rivals}`
	elseif (deaths[me] or 0) > 0 then
		return `died against {rivals}`
	end
	return `tied with {rivals}`
end

return words
