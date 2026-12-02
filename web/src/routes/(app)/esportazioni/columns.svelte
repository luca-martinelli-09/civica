<script lang="ts">
	import ArrowDownIcon from '@lucide/svelte/icons/arrow-down';
	import ArrowUpIcon from '@lucide/svelte/icons/arrow-up';
	import Choice from '#lib/components/app/choice.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Colonne da tenere, nel loro ordine, e la colonna per l'ordine delle righe. */
	let {
		all,
		columns,
		sort,
		onchange
	}: {
		/** Tutte le intestazioni dell'elenco. */
		all: string[];
		/** `columns` dell'indirizzo: intestazioni separate da `|`, vuoto = tutte. */
		columns: string;
		sort: string;
		onchange: (change: { columns?: string; sort?: string }) => void;
	} = $props();

	const chosen = $derived.by(() => {
		const picked = columns.split('|').filter((c) => all.includes(c));
		return picked.length ? picked : all;
	});
	const rest = $derived(all.filter((c) => !chosen.includes(c)));
	const desc = $derived(sort.startsWith('-'));
	const by = $derived(desc ? sort.slice(1) : sort);

	function set(list: string[]) {
		// tutte, nell'ordine dell'elenco: nessun parametro
		onchange({ columns: list.join('|') === all.join('|') ? '' : list.join('|') });
	}
	function move(c: string, step: number) {
		const list = [...chosen];
		const i = list.indexOf(c);
		const j = i + step;
		if (j < 0 || j >= list.length) return;
		[list[i], list[j]] = [list[j], list[i]];
		set(list);
	}
</script>

<div class="flex flex-col gap-4">
	<div class="grid gap-3 sm:grid-cols-2">
		<Field.Field>
			<Field.FieldLabel for="lc-sort">{m.exp_sort()}</Field.FieldLabel>
			<Choice
				id="lc-sort"
				items={[
					{ value: '', label: m.exp_sort_default() },
					...all.map((h) => ({ value: h, label: h }))
				]}
				value={by}
				onchange={(v) => onchange({ sort: v && desc ? `-${v}` : v })}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="lc-direction">{m.exp_direction()}</Field.FieldLabel>
			<Choice
				id="lc-direction"
				disabled={!by}
				items={[
					{ value: 'asc', label: m.exp_ascending() },
					{ value: 'desc', label: m.exp_descending() }
				]}
				value={desc ? 'desc' : 'asc'}
				onchange={(v) => onchange({ sort: v === 'desc' ? `-${by}` : by })}
			/>
		</Field.Field>
	</div>
	<Field.FieldSet>
		<Field.FieldLegend variant="label">{m.exp_columns()}</Field.FieldLegend>
		<ul class="flex flex-col">
			{#each chosen as c, i (c)}
				<li class="flex min-h-10 items-center gap-2 text-sm">
					<Checkbox
						id="lc-{i}"
						checked
						disabled={chosen.length === 1}
						onCheckedChange={() => set(chosen.filter((x) => x !== c))}
					/>
					<label for="lc-{i}" class="flex-1">{c}</label>
					<Button
						size="icon-sm"
						variant="ghost"
						disabled={i === 0}
						aria-label={m.exp_move_up({ name: c })}
						onclick={() => move(c, -1)}
					>
						<ArrowUpIcon />
					</Button>
					<Button
						size="icon-sm"
						variant="ghost"
						disabled={i === chosen.length - 1}
						aria-label={m.exp_move_down({ name: c })}
						onclick={() => move(c, 1)}
					>
						<ArrowDownIcon />
					</Button>
				</li>
			{/each}
			{#each rest as c, i (c)}
				<li class="flex min-h-10 items-center gap-2 text-sm text-muted-foreground">
					<Checkbox id="lr-{i}" onCheckedChange={() => set([...chosen, c])} />
					<label for="lr-{i}" class="flex-1">{c}</label>
				</li>
			{/each}
		</ul>
	</Field.FieldSet>
</div>
