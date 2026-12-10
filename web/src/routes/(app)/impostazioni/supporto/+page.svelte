<script lang="ts">
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Gli accessi del servizio di assistenza all'ente: chi, come chi, perché, quando e che cosa ha cambiato. */
	let { data }: PageProps = $props();
	const when = (d: string) =>
		new Date(d).toLocaleString(getLocale(), { dateStyle: 'medium', timeStyle: 'short' });
</script>

<svelte:head><title>{m.support_title()} · {m.app_name()}</title></svelte:head>

<header class="flex flex-col gap-1">
	<h1 class="text-2xl leading-tight font-semibold tracking-tight">{m.support_title()}</h1>
	<p class="max-w-3xl text-sm text-muted-foreground">{m.support_description()}</p>
</header>

<Card.Root class="py-0">
	{#if data.accesses.length === 0}
		<Card.Content class="py-6 text-sm text-muted-foreground">{m.support_none()}</Card.Content>
	{:else}
		<Table.Root>
			<Table.Header>
				<Table.Row>
					<Table.Head>{m.support_when()}</Table.Head>
					<Table.Head>{m.support_operator()}</Table.Head>
					<Table.Head>{m.support_reason()}</Table.Head>
					<Table.Head class="text-right">{m.support_changes()}</Table.Head>
				</Table.Row>
			</Table.Header>
			<Table.Body>
				{#each data.accesses as a (a.id)}
					<Table.Row>
						<Table.Cell class="tabular-nums">
							{when(a.started_at)}
							<span class="block text-xs text-muted-foreground">
								{a.claimed_at ? m.support_until({ when: when(a.ends_at) }) : m.support_not_used()}
							</span>
						</Table.Cell>
						<Table.Cell>
							{a.operator_name}
							<span class="block text-xs text-muted-foreground"
								>{m.support_as({ email: a.account_email })}</span
							>
						</Table.Cell>
						<Table.Cell class="whitespace-normal">{a.reason}</Table.Cell>
						<Table.Cell class="text-right tabular-nums">{a.changes}</Table.Cell>
					</Table.Row>
				{/each}
			</Table.Body>
		</Table.Root>
	{/if}
</Card.Root>
