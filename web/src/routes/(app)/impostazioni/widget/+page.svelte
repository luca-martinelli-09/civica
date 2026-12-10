<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { invalidateAll } from '$app/navigation';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { embedCode } from '#lib/widget.js';
	import WidgetCard from './widget-card.svelte';
	import WidgetDialog from './widget-dialog.svelte';
	import type { PageProps } from './$types';

	/** I widget per i siti dell'ente, come in pretix: uno per spazio, evento, tag o elenco, con lo stile. */
	let { data }: PageProps = $props();

	let open = $state(false);
	let editing = $state<Schemas['Widget'] | null>(null);
	let shown = $state<Schemas['Widget'] | null>(null);
	let error = $state<string | null>(null);
	const kinds: Record<string, () => string> = {
		activities: m.widget_kind_activities,
		spaces: m.widget_kind_spaces
	};
	const targetName = (w: Schemas['Widget']) =>
		!w.target
			? m.widget_target_all()
			: w.target.startsWith('#')
				? w.target
				: (data.spaces.find((x) => x.code === w.target)?.name ?? w.target);

	function edit(w: Schemas['Widget'] | null) {
		editing = w;
		open = true;
	}
	async function remove(w: Schemas['Widget']) {
		error = null;
		try {
			await api(`/widgets/${w.id}`, { method: 'DELETE' });
			if (shown?.id === w.id) shown = null;
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
	let ask = $state<Confirmation | null>(null);
</script>

<svelte:head><title>{m.widget_title()} · {m.app_name()}</title></svelte:head>

<PageHeader title={m.widget_title()} description={m.widget_description()}>
	<Button onclick={() => edit(null)}>
		<PlusIcon data-icon="inline-start" />
		{m.widget_new()}
	</Button>
</PageHeader>

<Card.Root>
	<Card.Content>
		{#if data.widgets.length === 0}
			<p class="text-sm text-muted-foreground">{m.widget_none()}</p>
		{:else}
			<Table.Root>
				<Table.Header>
					<Table.Row>
						<Table.Head>{m.org_name()}</Table.Head>
						<Table.Head>{m.widget_kind()}</Table.Head>
						<Table.Head>{m.widget_target()}</Table.Head>
						<Table.Head><span class="sr-only">{m.widget_actions()}</span></Table.Head>
					</Table.Row>
				</Table.Header>
				<Table.Body>
					{#each data.widgets as w (w.id)}
						<Table.Row>
							<Table.Cell>
								<span class="flex items-center gap-2">
									<span
										class="size-3 shrink-0 rounded-full border"
										style:background-color={w.style.primary}
									></span>
									{w.name}
								</span>
							</Table.Cell>
							<Table.Cell>{kinds[w.kind]?.() ?? w.kind}</Table.Cell>
							<Table.Cell>{targetName(w)}</Table.Cell>
							<Table.Cell class="text-right whitespace-nowrap">
								<Button variant="ghost" size="sm" onclick={() => (shown = w)}>
									{m.widgets_snippet()}
								</Button>
								<Button variant="ghost" size="sm" onclick={() => edit(w)}>{m.edit()}</Button>
								<Button
									variant="ghost"
									size="sm"
									onclick={() =>
										(ask = {
											title: m.widget_remove_confirm({ name: w.name }),
											run: () => remove(w)
										})}>{m.widget_remove()}</Button
								>
							</Table.Cell>
						</Table.Row>
					{/each}
				</Table.Body>
			</Table.Root>
		{/if}
		{#if error}<ErrorAlert message={error} />{/if}
		{#if shown}
			<Field.Field class="mt-4">
				<Field.FieldLabel for="widget-code-snippet">
					{m.widget_snippet_of({ name: shown.name })}
				</Field.FieldLabel>
				<Textarea
					id="widget-code-snippet"
					rows={3}
					readonly
					class="font-mono text-xs"
					value={embedCode(`/widget/w/${shown.code}`, shown.name)}
				/>
				<Field.FieldDescription>{m.widget_snippet_hint()}</Field.FieldDescription>
			</Field.Field>
		{/if}
	</Card.Content>
</Card.Root>

<WidgetCard origins={data.origins} />

<WidgetDialog bind:open widget={editing} spaces={data.spaces} />

<ConfirmDialog bind:confirmation={ask} />
