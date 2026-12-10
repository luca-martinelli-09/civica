<script lang="ts">
	import PageSection from '#lib/components/app/page-section.svelte';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Add-on: altre offerte che si prendono solo insieme a un'iscrizione a questa. */
	let {
		offer,
		addons,
		offers
	}: { offer: string; addons: Schemas['Addon'][]; offers: Schemas['Offer'][] } = $props();

	let open = $state(false);
	let picked = $state<string[]>([]);
	const others = $derived(offers.filter((o) => o.id !== offer));

	const save = () =>
		api(`/offers/${offer}/addons`, {
			method: 'PUT',
			body: { addon_offer_ids: picked } satisfies Schemas['AddonsInput']
		});
</script>

<PageSection title={m.addons_title()}>
	{#snippet description()}{addons.length
			? addons.map((a) => a.name).join(' · ')
			: m.addons_empty()}{/snippet}
	<div class="flex flex-wrap items-center gap-2">
		<Button
			variant="outline"
			disabled={others.length === 0}
			onclick={() => ((picked = addons.map((a) => a.offer_id)), (open = true))}
		>
			<PencilIcon data-icon="inline-start" />
			{m.addons_edit()}
		</Button>
	</div>
</PageSection>

<FormDialog bind:open title={m.addons_title()} onsubmit={save}>
	<Field.FieldSet>
		<Field.FieldLegend variant="label">{m.addons_pick()}</Field.FieldLegend>
		{#each others as o (o.id)}
			<Field.Field orientation="horizontal">
				<Checkbox
					id="addon-{o.id}"
					checked={picked.includes(o.id)}
					onCheckedChange={(v) =>
						(picked = v ? [...picked, o.id] : picked.filter((x) => x !== o.id))}
				/>
				<Field.FieldLabel for="addon-{o.id}" class="font-normal">{o.name}</Field.FieldLabel>
			</Field.Field>
		{/each}
	</Field.FieldSet>
</FormDialog>
