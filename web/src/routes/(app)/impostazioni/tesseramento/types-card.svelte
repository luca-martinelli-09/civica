<script lang="ts">
	import { resolve } from '$app/paths';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import type { Schemas } from '#lib/api.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { m } from '#lib/paraglide/messages.js';

	let { entity, types }: { entity: string; types: Schemas['MembershipType'][] } = $props();

	const admissions: Record<string, () => string> = {
		board_resolution: m.admission_board_resolution,
		on_payment_with_ratification: m.admission_on_payment_with_ratification,
		delegated: m.admission_delegated
	};

	const edit = (id: string) => resolve('/(app)/impostazioni/tesseramento/tipi/[id]', { id });
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.ms_types()}</h2></Card.Title>
		{#if types.length === 0}<Card.Description>{m.ms_types_empty()}</Card.Description>{/if}
	</Card.Header>
	{#if types.length > 0}
		<Card.Content>
			<ul class="flex flex-col divide-y rounded-md border">
				{#each types as t (t.id)}
					<li class="flex items-center gap-3 px-3 py-2" class:opacity-60={!t.active}>
						<div class="flex min-w-0 flex-1 flex-col gap-1">
							<span class="font-medium">{t.name}</span>
							<div class="flex flex-wrap gap-1">
								<Badge variant="secondary">
									{m.ms_type_summary({
										period: t.period_kind === 'fixed' ? m.ms_period_fixed() : m.ms_period_rolling(),
										months: t.duration_months
									})}
								</Badge>
								<Badge variant="outline"
									>{admissions[t.admission_mode]?.() ?? t.admission_mode}</Badge
								>
							</div>
						</div>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.ms_type_edit({ name: t.name })}
							href={edit(t.id)}
						>
							<PencilIcon />
						</Button>
					</li>
				{/each}
			</ul>
		</Card.Content>
	{/if}
	<Card.Footer>
		<Button
			variant="outline"
			href={entity ? `${edit('nuovo')}?entita=${entity}` : undefined}
			disabled={!entity}
		>
			<PlusIcon data-icon="inline-start" />
			{m.ms_type_new()}
		</Button>
	</Card.Footer>
</Card.Root>
