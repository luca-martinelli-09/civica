<script lang="ts">
	import PlusIcon from '@lucide/svelte/icons/plus';
	import TaskCard from '#lib/components/tasks/task-card.svelte';
	import TaskSheet, { type TaskTarget } from '#lib/components/tasks/task-sheet.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	let target = $state<TaskTarget | null>(null);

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
	<title>{m.nav_my_tasks()} · {m.app_name()}</title>
</svelte:head>

<header class="flex flex-wrap items-end justify-between gap-3">
	<h1 class="text-[28px] leading-tight font-[650] tracking-[-0.02em]">{m.nav_my_tasks()}</h1>
	<Button onclick={() => (target = { id: null, projectId: null })}>
		<PlusIcon data-icon="inline-start" />
		{m.tasks_new()}
	</Button>
</header>

{#if groups.length === 0}
	<p class="text-muted-foreground">{m.tasks_mine_empty()}</p>
{/if}
{#each groups as g (g.key)}
	<section class="flex max-w-2xl flex-col gap-2" aria-labelledby="group-{g.key || 'none'}">
		<h2 id="group-{g.key || 'none'}" class="text-sm font-medium">{g.title}</h2>
		{#each g.items as t (t.id)}
			<TaskCard
				task={t}
				showStatus
				onopen={() => (target = { id: t.id, projectId: t.project_id ?? null })}
			/>
		{/each}
	</section>
{/each}

<TaskSheet bind:target />
