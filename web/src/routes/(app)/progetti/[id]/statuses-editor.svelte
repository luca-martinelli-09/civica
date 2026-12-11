<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import ArrowDownIcon from '@lucide/svelte/icons/arrow-down';
	import ArrowUpIcon from '@lucide/svelte/icons/arrow-up';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import XIcon from '@lucide/svelte/icons/x';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Gli stati di un progetto o, senza progetto, quelli predefiniti dell'ente: nome, tipo e ordine. */
	let {
		path,
		statuses,
		readonly = false
	}: { path: string; statuses: Schemas['Status'][]; readonly?: boolean } = $props();

	type Row = { id?: string; name: string; category: string };
	let rows = $state<Row[]>([]);
	let removed = $state<Schemas['Status'][]>([]);
	let moves = $state<Record<string, string>>({});
	let error = $state<string | null>(null);
	let busy = $state(false);

	$effect(() => {
		rows = statuses.map((s) => ({ id: s.id, name: s.name, category: s.category }));
		removed = [];
		moves = {};
	});

	const categories = [
		{ value: 'open', label: m.tasks_category_open() },
		{ value: 'waiting', label: m.tasks_category_waiting() },
		{ value: 'closed', label: m.tasks_category_closed() }
	];
	// le cose da fare di uno stato tolto passano a uno che resta (e che esiste già)
	const targets = $derived(rows.filter((r) => r.id).map((r) => ({ value: r.id!, label: r.name })));
	// di base il primo che resta della stessa categoria: togliere "Annullato" non riapre le annullate
	const fallback = (r: Schemas['Status']) =>
		(rows.find((x) => x.id && x.category === r.category) ?? rows.find((x) => x.id))?.id;
	const target = (r: Schemas['Status']) => moves[r.id] ?? fallback(r);

	function move(i: number, by: number) {
		const next = [...rows];
		[next[i], next[i + by]] = [next[i + by], next[i]];
		rows = next;
	}

	function remove(i: number) {
		const row = rows[i];
		const old = statuses.find((s) => s.id === row.id);
		if (old) removed = [...removed, old];
		rows = rows.filter((_, j) => j !== i);
	}

	async function save(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		error = null;
		try {
			const body = {
				statuses: rows,
				moves: Object.fromEntries(removed.filter((r) => target(r)).map((r) => [r.id, target(r)]))
			} satisfies Schemas['StatusesInput'];
			await api(path, { method: 'PUT', body });
			await invalidateAll();
		} catch (e) {
			error =
				e instanceof ApiError
					? [e.message, e.detail].filter(Boolean).join(' ')
					: m.error_internal();
		} finally {
			busy = false;
		}
	}
</script>

<form class="flex flex-col gap-3" onsubmit={save}>
	{#if error}<ErrorAlert message={error} />{/if}
	{#if readonly}<p class="text-sm text-muted-foreground">{m.error_project_archived()}</p>{/if}
	<fieldset class="contents" disabled={readonly}>
		<ul class="flex flex-col gap-2">
			{#each rows as r, i (r.id ?? i)}
				<li class="flex flex-wrap items-center gap-2">
					<Input
						class="min-w-32 flex-1"
						aria-label={m.tasks_status_name()}
						required
						bind:value={r.name}
					/>
					<Choice
						class="w-36"
						aria-label={m.tasks_status_category()}
						items={categories}
						bind:value={r.category}
					/>
					<div class="flex">
						<Button
							type="button"
							variant="ghost"
							size="icon-sm"
							aria-label={m.home_move_up()}
							disabled={i === 0}
							onclick={() => move(i, -1)}
						>
							<ArrowUpIcon />
						</Button>
						<Button
							type="button"
							variant="ghost"
							size="icon-sm"
							aria-label={m.home_move_down()}
							disabled={i === rows.length - 1}
							onclick={() => move(i, 1)}
						>
							<ArrowDownIcon />
						</Button>
						<Button
							type="button"
							variant="ghost"
							size="icon-sm"
							aria-label={m.states_remove({ label: r.name })}
							onclick={() => remove(i)}
						>
							<XIcon />
						</Button>
					</div>
				</li>
			{/each}
		</ul>
		{#each removed as r (r.id)}
			<Field.Field>
				<Field.FieldLabel for="move-{r.id}"
					>{m.tasks_status_move({ name: r.name })}</Field.FieldLabel
				>
				<Choice
					id="move-{r.id}"
					items={targets}
					value={target(r) ?? ''}
					onchange={(v) => (moves[r.id] = v)}
				/>
			</Field.Field>
		{/each}
		<div class="flex flex-wrap gap-2">
			<Button
				type="button"
				variant="outline"
				size="sm"
				onclick={() => (rows = [...rows, { name: '', category: 'open' }])}
			>
				<PlusIcon data-icon="inline-start" />
				{m.states_add()}
			</Button>
			<Button type="submit" size="sm" variant="outline" disabled={busy}>
				{#if busy}<Spinner data-icon="inline-start" />{/if}
				{m.save()}
			</Button>
		</div>
	</fieldset>
</form>
