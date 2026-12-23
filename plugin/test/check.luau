--!strict
local check = { passes = 0, failures = 0 }

local function same(a: any, b: any): boolean
	if type(a) ~= "table" or type(b) ~= "table" then
		return a == b
	end
	for key, value in a do
		if not same(value, b[key]) then
			return false
		end
	end
	for key in b do
		if a[key] == nil then
			return false
		end
	end
	return true
end

local function shown(value: any): string
	if type(value) ~= "table" then
		return tostring(value)
	end
	local parts = {}
	for key, item in value do
		table.insert(parts, `{key}={shown(item)}`)
	end
	return `\{{table.concat(parts, ", ")}}`
end

function check.is(what: string, got: any, wanted: any)
	if same(got, wanted) then
		check.passes += 1
	else
		check.failures += 1
		print(`FAILED {what}\n  got    {shown(got)}\n  wanted {shown(wanted)}`)
	end
end

return check
