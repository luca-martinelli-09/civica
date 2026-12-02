<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Un carnet o abbonamento della persona valido per lo spazio: si può usare invece di pagare. */
	let {
		person,
		space,
		pass = $bindable(null)
	}: { person: string; space: string; pass: string | null } = $props();

	let passes = $state<Schemas['Pass'][]>([]);
	$effect(() => {
		const p = person;
		pass = null;
		if (!p) return;
		api<Schemas['Pass'][]>(`/persons/${p}/passes`)
			.then((r) => (passes = r))
			.catch(() => (passes = []));
	});
	const today = new Date().toLocaleDateString('sv');
	const usable = $derived(
		passes.filter(
			(p) =>
				p.valid_to >= today &&
				(p.remaining == null || p.remaining > 0) &&
				(p.space_ids.length === 0 || p.space_ids.includes(space))
		)
	);
</script>

{#each usable as p (p.id)}
	<label class="flex min-h-11 items-center gap-3 text-sm">
		<Checkbox checked={pass === p.id} onCheckedChange={(on) => (pass = on ? p.id : null)} />
		{p.remaining == null
			? m.pass_use_season({ name: p.offer_name })
			: m.pass_use_units({ name: p.offer_name, left: p.remaining })}
	</label>
{/each}
