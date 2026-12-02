<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Avvisi: un solo amministratore, mandati in scadenza, consegne ancora aperte. */
	let { warnings }: { warnings: Schemas['GovernanceWarnings'] } = $props();
	const day = (d: string) => new Date(d).toLocaleDateString(getLocale(), { dateStyle: 'medium' });
	async function done(id: string) {
		await api(`/tasks/${id}/done`, {
			method: 'POST',
			body: { note: null } satisfies Schemas['TaskDone']
		});
		await invalidateAll();
	}
</script>

{#if warnings.single_admin}
	<Alert.Root variant="destructive" class="max-w-6xl">
		<Alert.Title>{m.gov_single_admin()}</Alert.Title>
		<Alert.Description>{m.gov_single_admin_hint()}</Alert.Description>
	</Alert.Root>
{/if}

{#if warnings.terms_ending.length || warnings.handovers.length}
	<Card.Root class="max-w-6xl">
		<Card.Header><Card.Title><h2>{m.gov_warnings()}</h2></Card.Title></Card.Header>
		<Card.Content class="flex flex-col gap-4 text-sm">
			{#each warnings.terms_ending as o (o.id)}
				<p>
					{m.gov_term_ending({
						name: o.person_name,
						role: o.role_label,
						date: day(o.term_ends_on ?? '')
					})}
				</p>
			{/each}
			{#each warnings.handovers as h (h.office.id)}
				<section class="flex flex-col gap-1">
					<h3 class="font-medium">
						<a
							class="underline-offset-2 hover:underline"
							href={resolve('/(app)/persone/[id]', { id: h.office.person_id })}
							>{h.office.person_name}</a
						>
						· {h.office.role_label}
						{h.office.ended_on ? ` · ${m.gov_ended_on({ date: day(h.office.ended_on) })}` : ''}
					</h3>
					<ul class="flex flex-col divide-y rounded-md border">
						{#each h.tasks as t (t.id)}
							<li class="flex items-center gap-2 px-3 py-1.5">
								<span
									class={t.status === 'done'
										? 'flex-1 text-muted-foreground line-through'
										: 'flex-1'}>{t.title}</span
								>
								{#if t.status === 'open'}
									<Button size="sm" variant="ghost" onclick={() => done(t.id)}
										>{m.gov_task_done()}</Button
									>
								{/if}
							</li>
						{/each}
					</ul>
				</section>
			{/each}
		</Card.Content>
	</Card.Root>
{/if}
