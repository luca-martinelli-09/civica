<script lang="ts">
	import type { Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { money } from '#lib/revenue.js';

	/** Le scelte delle opzioni di un'offerta: caselle per le opzioni, una tendina per le dipendenti. */
	let {
		prefix,
		options,
		chosen = $bindable()
	}: { prefix: string; options: Schemas['OfferOption'][]; chosen: string[] } = $props();

	const top = $derived(options.filter((o) => !o.per_choice_of));
	const toggle = (id: string, on: boolean) =>
		(chosen = on ? [...chosen, id] : chosen.filter((c) => c !== id));

	/** Scelta dipendente unica per una scelta madre: sostituisce la precedente. */
	function pickChild(o: Schemas['OfferOption'], parent: string, id: string) {
		const siblings = o.choices.filter((c) => c.parent === parent).map((c) => c.id);
		chosen = [...chosen.filter((c) => !siblings.includes(c)), ...(id ? [id] : [])];
	}
</script>

{#each top as o (o.code)}
	<Field.FieldSet>
		<Field.FieldLegend variant="label">{o.label}</Field.FieldLegend>
		{#each o.choices as c (c.code)}
			<Field.Field orientation="horizontal">
				<Checkbox
					id="{prefix}-{c.id}"
					checked={chosen.includes(c.id!)}
					onCheckedChange={(on) => toggle(c.id!, on)}
				/>
				<Field.FieldLabel for="{prefix}-{c.id}" class="font-normal">
					{c.label}
					{#if c.capacity}<span class="text-xs text-muted-foreground">({c.taken}/{c.capacity})</span
						>{/if}
					{#if c.price_cents}<span class="text-xs text-muted-foreground"
							>+{money(c.price_cents)}</span
						>{/if}
				</Field.FieldLabel>
			</Field.Field>
			{#each options.filter((d) => d.per_choice_of === o.code) as d (d.code)}
				{#if chosen.includes(c.id!)}
					<Choice
						class="ml-6 w-auto"
						aria-label={`${d.label} · ${c.label}`}
						items={[
							{ value: '', label: `${d.label}…` },
							...d.choices
								.filter((k) => k.parent === c.code)
								.map((k) => ({
									value: k.id!,
									label: `${k.label}${k.capacity ? ` (${k.taken}/${k.capacity})` : ''}`
								}))
						]}
						value={chosen.find((x) => d.choices.some((k) => k.id === x && k.parent === c.code)) ??
							''}
						onchange={(v) => pickChild(d, c.code, v)}
					/>
				{/if}
			{/each}
		{/each}
	</Field.FieldSet>
{/each}
