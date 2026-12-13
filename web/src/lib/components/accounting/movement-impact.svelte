<script lang="ts" module>
	import { api, type Schemas } from '#lib/api.js';

	/** Cosa toccano i movimenti scelti, prima di correggerli o toglierli. */
	export const impactOf = (movements: Pick<Schemas['Movement'], 'source' | 'source_id'>[]) =>
		api<Schemas['MovementImpact'][]>('/movements/impact', {
			method: 'POST',
			body: {
				movements: movements.map((mv) => ({ source: mv.source, source_id: mv.source_id }))
			} satisfies Schemas['ImpactInput']
		});
</script>

<script lang="ts">
	import InfoIcon from '@lucide/svelte/icons/info';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Gli avvisi prima di correggere o togliere un movimento: la riga della banca che si scollega,
	 * ricevute e fatture che non cambiano, gli addebiti che tornano da pagare. Non bloccano.
	 */
	let {
		impact,
		removing = false,
		error = null
	}: {
		impact: Schemas['MovementImpact'] | null;
		removing?: boolean;
		/** Gli avvisi non si sono potuti leggere: lo si dice, invece di tacere le conseguenze. */
		error?: string | null;
	} = $props();

	const lines = $derived.by(() => {
		if (!impact) return [];
		const out: string[] = [];
		if (impact.bank_booked_on) {
			const day = date(impact.bank_booked_on);
			out.push(
				removing ? m.movement_impact_bank_remove({ day }) : m.movement_impact_bank_edit({ day })
			);
		}
		if (impact.documents.length)
			out.push(m.movement_impact_documents({ numbers: impact.documents.join(', ') }));
		if (impact.charges > 0)
			out.push(
				removing
					? m.movement_impact_charges_remove({ count: impact.charges })
					: m.movement_impact_charges_edit({ count: impact.charges })
			);
		if (impact.in_closing) out.push(m.movement_impact_closing());
		return out;
	});
</script>

{#if error}<ErrorAlert message={error} />{/if}
{#if lines.length}
	<Alert.Root>
		<InfoIcon />
		<Alert.Description>
			<ul class="flex flex-col gap-1">
				{#each lines as line (line)}<li>{line}</li>{/each}
			</ul>
		</Alert.Description>
	</Alert.Root>
{/if}
