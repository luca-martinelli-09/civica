<script lang="ts">
	import PlusIcon from '@lucide/svelte/icons/plus';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import TaskCard, { taskHref } from '#lib/components/tasks/task-card.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	// per scadenza (le scadute vengono prima, senza scadenza in fondo), poi raggruppate per progetto
	// nell'ordine in cui compaiono
	const groups = $derived.by(() => {
		const sorted = [...data.tasks].sort((a, b) =>
			(a.due_on ?? '9999').localeCompare(b.due_on ?? '9999')
		);
		const out: { key: string; title: string; items: typeof sorted }[] = [];
		for (const t of sorted) {
			const key = t.project_id ?? '';
			let group = out.find((g) => g.key === key);
			if (!group)
				out.push((group = { key, title: t.project_name ?? m.tasks_no_project(), items: [] }));
			group.items.push(t);
		}
		return out;
	});
</script>

<svelte:head>
	<title>{m.nav_my_tasks()} · {data.site.name}</title>
</svelte:head>

<PageHeader title={m.nav_my_tasks()}>
	<Button href={taskHref('nuova')}>
		<PlusIcon data-icon="inline-start" />
		{m.tasks_new()}
	</Button>
</PageHeader>

{#if groups.length === 0}
	<EmptyState title={m.tasks_mine_empty()} />
{/if}
{#each groups as g (g.key)}
	<section class="flex flex-col gap-2" aria-labelledby="group-{g.key || 'none'}">
		<h2 id="group-{g.key || 'none'}" class="text-sm font-medium">{g.title}</h2>
		{#each g.items as t (t.id)}
			<TaskCard task={t} showStatus />
		{/each}
	</section>
{/each}
