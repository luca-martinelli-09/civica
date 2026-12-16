<script lang="ts">
	import PlusIcon from '@lucide/svelte/icons/plus';
	import XIcon from '@lucide/svelte/icons/x';
	import Choice from '#lib/components/app/choice.svelte';
	import SearchChoice from '#lib/components/app/search-choice.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { Condition, FieldOption, Op } from './query.js';

	/** Condizioni tutte vere: campo, condizione e valore, una per riga. */
	let {
		list = $bindable(),
		fields,
		id,
		add = true
	}: {
		list: Condition[];
		fields: FieldOption[];
		id: string;
		/** Il pulsante per aggiungere una condizione; senza, sta nell'intestazione della card. */
		add?: boolean;
	} = $props();

	const labels: Record<Op, () => string> = {
		eq: m.qx_op_eq,
		ne: m.qx_op_ne,
		gt: m.qx_op_gt,
		ge: m.qx_op_ge,
		lt: m.qx_op_lt,
		le: m.qx_op_le,
		notlt: m.qx_op_notlt,
		contains: m.qx_op_contains,
		startswith: m.qx_op_startswith,
		null: m.qx_op_null,
		notnull: m.qx_op_notnull
	};
	const codesOf = (path: string) => fields.find((f) => f.value === path)?.codes ?? [];
	const kindOf = (path: string) => fields.find((f) => f.value === path)?.kind ?? 'text';
	function ops(path: string): Op[] {
		if (codesOf(path).length) return ['eq', 'ne', 'null', 'notnull'];
		switch (kindOf(path)) {
			case 'text':
				return ['eq', 'ne', 'contains', 'startswith', 'null', 'notnull'];
			case 'bool':
				return ['eq'];
			default:
				return ['eq', 'ne', 'gt', 'ge', 'lt', 'le', 'notlt', 'null', 'notnull'];
		}
	}
	function pick(i: number, path: string) {
		const value = kindOf(path) === 'bool' ? 'true' : (codesOf(path)[0]?.value ?? '');
		list[i] = { path, op: ops(path)[0], value };
	}
</script>

<div class="flex flex-col gap-2">
	{#each list as c, i (i)}
		<div class="grid gap-2 sm:grid-cols-[minmax(0,2fr)_minmax(0,1fr)_minmax(0,1.5fr)_auto]">
			<SearchChoice
				id="{id}-{i}"
				aria-label={m.qx_field()}
				items={fields.map((f) => ({ value: f.value, label: f.label }))}
				value={c.path}
				clearable={false}
				onchange={(v) => pick(i, v)}
			/>
			<Choice
				aria-label={m.qx_operator()}
				items={ops(c.path).map((o) => ({ value: o, label: labels[o]() }))}
				value={c.op}
				onchange={(v) => (list[i] = { ...c, op: v as Op })}
			/>
			{#if c.op === 'null' || c.op === 'notnull'}
				<span></span>
			{:else if codesOf(c.path).length}
				<Choice
					aria-label={m.qx_value()}
					items={codesOf(c.path)}
					value={c.value}
					onchange={(v) => (list[i] = { ...c, value: v })}
				/>
			{:else if kindOf(c.path) === 'bool'}
				<Choice
					aria-label={m.qx_value()}
					items={[
						{ value: 'true', label: m.yes() },
						{ value: 'false', label: m.qx_no() }
					]}
					value={c.value}
					onchange={(v) => (list[i] = { ...c, value: v })}
				/>
			{:else}
				<Input
					aria-label={m.qx_value()}
					type={kindOf(c.path) === 'date' ? 'date' : 'text'}
					inputmode={['number', 'money'].includes(kindOf(c.path)) ? 'decimal' : undefined}
					value={c.value}
					oninput={(e) => (list[i] = { ...c, value: e.currentTarget.value })}
				/>
			{/if}
			<Button
				variant="ghost"
				size="icon"
				aria-label={m.qx_remove()}
				onclick={() => (list = list.filter((_, j) => j !== i))}
			>
				<XIcon />
			</Button>
		</div>
	{/each}
	{#if add}
		<Button
			variant="ghost"
			size="sm"
			class="w-fit"
			disabled={fields.length === 0}
			onclick={() => (list = [...list, { path: '', op: 'eq', value: '' }])}
		>
			<PlusIcon data-icon="inline-start" />
			{m.qx_add_condition()}
		</Button>
	{/if}
</div>
