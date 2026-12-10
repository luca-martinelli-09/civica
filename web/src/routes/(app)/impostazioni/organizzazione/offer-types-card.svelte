<script lang="ts">
	import { resolve } from '$app/paths';
	import PageSection from '#lib/components/app/page-section.svelte';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import type { Schemas } from '#lib/api.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';

	// la modifica è sulla pagina tipi-offerta/[id], che carica da sé stati ereditati e regole fiscali
	let { types }: { types: Schemas['OfferType'][] } = $props();

	const deliveries: Record<string, () => string> = {
		group: m.delivery_group,
		individual: m.delivery_individual,
		shifts: m.delivery_shifts,
		membership: m.delivery_membership
	};
	const href = (id: string) =>
		resolve('/(app)/impostazioni/organizzazione/tipi-offerta/[id]', { id });
</script>

<PageSection title={m.offer_types_title()}>
	{#snippet description()}{types.length === 0
			? m.offer_types_empty()
			: m.offer_types_description()}{/snippet}
	{#if types.length > 0}
		<div>
			<ul class="flex flex-col divide-y rounded-md border">
				{#each types as t (t.id)}
					<li class="flex items-center gap-3 px-3 py-2" class:opacity-60={!t.active}>
						<div class="flex min-w-0 flex-1 flex-col gap-1">
							<span class="font-medium">{t.name}</span>
							<div class="flex flex-wrap gap-1">
								<Badge variant="secondary">{deliveries[t.delivery]?.() ?? t.delivery}</Badge>
								<Badge variant="outline">
									{m.states_occurrence()}: {t.occurrence.states.length}
								</Badge>
								<Badge variant="outline">
									{m.states_attendance()}: {t.attendance.states.length}
								</Badge>
							</div>
						</div>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.offer_types_edit({ name: t.name })}
							href={href(t.id)}
						>
							<PencilIcon />
						</Button>
					</li>
				{/each}
			</ul>
		</div>
	{/if}
	<div class="flex flex-wrap items-center gap-2">
		<Button variant="outline" href={href('nuovo')}>
			<PlusIcon data-icon="inline-start" />
			{m.offer_types_new()}
		</Button>
	</div>
</PageSection>
