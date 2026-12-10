<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { resolve } from '$app/paths';
	import ExternalLinkIcon from '@lucide/svelte/icons/external-link';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { stateLabel } from './practice.js';
	import type { PageProps } from './$types';

	/** Pratiche: servizi a terzi, sponsor, patrocini, contributi pubblici (questi in trasparenza). */
	let { data }: PageProps = $props();

	const day = (d: string) => new Date(d).toLocaleDateString(getLocale(), { dateStyle: 'medium' });
</script>

<svelte:head><title>{m.practice_title()} · {m.app_name()}</title></svelte:head>

<PageHeader
	title={m.practice_title()}
	count={data.practices.length}
	description={m.practice_description()}
>
	<Button variant="outline" href={resolve('/trasparenza')} target="_blank">
		<ExternalLinkIcon data-icon="inline-start" />
		{m.practice_transparency()}
	</Button>
	<Button href={resolve('/(app)/pratiche/nuova')}>
		<PlusIcon data-icon="inline-start" />
		{m.practice_new()}
	</Button>
</PageHeader>

{#if data.practices.length === 0}
	<p class="text-sm text-muted-foreground">{m.practice_none()}</p>
{:else}
	<Table.Root>
		<Table.Header>
			<Table.Row>
				<Table.Head>{m.practice_subject()}</Table.Head>
				<Table.Head>{m.practice_counterpart()}</Table.Head>
				<Table.Head>{m.practice_state()}</Table.Head>
				<Table.Head class="text-right">{m.practice_amount()}</Table.Head>
				<Table.Head>{m.practice_received()}</Table.Head>
				<Table.Head><span class="sr-only">{m.edit()}</span></Table.Head>
			</Table.Row>
		</Table.Header>
		<Table.Body>
			{#each data.practices as p (p.id)}
				<Table.Row>
					<Table.Cell class="whitespace-normal">
						<span class="block font-medium">{p.title}</span>
						<span class="text-muted-foreground">
							{p.type_name}{p.due_on ? ` · ${m.practice_due({ date: day(p.due_on) })}` : ''}
						</span>
					</Table.Cell>
					<Table.Cell>{p.organization_name ?? '—'}</Table.Cell>
					<Table.Cell>
						<div class="flex flex-wrap gap-1">
							<Badge variant="secondary">{stateLabel(p.state)}</Badge>
							{#if p.public_grant && p.received_on}
								<Badge variant="outline">
									{p.published ? m.practice_published() : m.practice_not_published()}
								</Badge>
							{/if}
						</div>
					</Table.Cell>
					<Table.Cell class="text-right tabular-nums">
						{p.amount_cents == null ? '—' : money(p.amount_cents)}
					</Table.Cell>
					<Table.Cell class="tabular-nums">
						{p.received_on && p.received_cents != null
							? `${money(p.received_cents)} · ${day(p.received_on)}`
							: '—'}
					</Table.Cell>
					<Table.Cell class="text-right">
						<Button
							size="sm"
							variant="ghost"
							href={resolve('/(app)/pratiche/[id]/modifica', { id: p.id })}>{m.edit()}</Button
						>
					</Table.Cell>
				</Table.Row>
			{/each}
		</Table.Body>
	</Table.Root>
{/if}
