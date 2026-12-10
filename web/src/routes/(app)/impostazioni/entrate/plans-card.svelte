<script lang="ts">
	import { resolve } from '$app/paths';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import type { Schemas } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Piani rate: righe con quota e regola di scadenza; valgono per gli addebiti futuri. */
	let { plans }: { plans: Schemas['InstallmentPlan'][] } = $props();

	function describe(rule: Record<string, unknown>) {
		if (rule.kind === 'fixed') return m.plans_rule_fixed_on({ date: String(rule.date) });
		if (rule.kind === 'after_enrollment') return m.plans_rule_after_on({ days: Number(rule.days) });
		return m.plans_rule_monthly_on({ day: Number(rule.day_of_month), count: Number(rule.count) });
	}

	const edit = (code: string) => resolve('/(app)/impostazioni/entrate/piani/[code]', { code });
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.plans_title()}</h2></Card.Title>
		<Card.Description>{plans.length ? m.plans_description() : m.plans_empty()}</Card.Description>
	</Card.Header>
	{#if plans.length > 0}
		<Card.Content>
			<ul class="flex flex-col divide-y rounded-md border">
				{#each plans as p (p.code)}
					<li class="flex items-center gap-3 px-3 py-2">
						<div class="flex min-w-0 flex-1 flex-col gap-1">
							<span class="font-medium">{p.name}</span>
							<span class="text-xs text-muted-foreground">
								{p.lines
									.map(
										(l) => `${l.share_bp / 100}% ${describe(l.due_rule as Record<string, unknown>)}`
									)
									.join(' · ')}
							</span>
						</div>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.plans_edit({ name: p.name })}
							href={edit(p.code)}
						>
							<PencilIcon />
						</Button>
					</li>
				{/each}
			</ul>
		</Card.Content>
	{/if}
	<Card.Footer>
		<Button variant="outline" href={edit('nuovo')}>
			<PlusIcon data-icon="inline-start" />
			{m.plans_new()}
		</Button>
	</Card.Footer>
</Card.Root>
