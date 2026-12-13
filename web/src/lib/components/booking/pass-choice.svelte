<script lang="ts">
	import { api, ApiError, errorText, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { today as todayIso } from '#lib/format.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Un carnet o abbonamento della persona valido per lo spazio: si può usare invece di pagare. */
	let {
		person,
		space,
		pass = $bindable(null)
	}: { person: string; space: string; pass: string | null } = $props();

	let passes = $state<Schemas['Pass'][]>([]);
	let error = $state<string | null>(null);
	$effect(() => {
		const p = person;
		pass = null;
		passes = [];
		error = null;
		if (!p) return;
		// cambiando persona, la risposta della persona di prima non scrive più
		let stale = false;
		api<Schemas['Pass'][]>(`/persons/${p}/passes`)
			.then((r) => !stale && (passes = r))
			.catch((e) => {
				// senza il permesso sui carnet si paga e basta; un altro errore si dice
				if (!stale && !(e instanceof ApiError && e.status === 403)) error = errorText(e);
			});
		return () => (stale = true);
	});
	const today = todayIso();
	const usable = $derived(
		passes.filter(
			(p) =>
				p.valid_to >= today &&
				(p.remaining == null || p.remaining > 0) &&
				(p.space_ids.length === 0 || p.space_ids.includes(space))
		)
	);
</script>

{#if error}<ErrorAlert message={error} />{/if}
{#each usable as p (p.id)}
	<label class="flex min-h-11 items-center gap-3 text-sm">
		<Checkbox checked={pass === p.id} onCheckedChange={(on) => (pass = on ? p.id : null)} />
		{p.remaining == null
			? m.pass_use_season({ name: p.offer_name })
			: m.pass_use_units({ name: p.offer_name, left: p.remaining })}
	</label>
{/each}
