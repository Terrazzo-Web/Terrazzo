use super::*;
use crate::geometry2::computed_point::PointSource;
use crate::geometry2::intersection::IntersectionIndex;
use crate::geometry2::intersection::PointCoordinates;

impl CanvasState {
    pub(super) fn refresh_computations(&self) {
        let dragging = self.model.borrow().point_dragging();
        if dragging {
            self.computation_phase.set(ComputationPhase::Dragging);
        } else if self.computation_phase.get_value_untracked() == ComputationPhase::Dragging {
            self.computation_phase.set(ComputationPhase::Settling);
        }
        self.rebuild_dependencies();
        self.prune_dependencies(BTreeSet::new());
        self.bind_intersections();

        // Free points are sources. All intersection results and derived-point
        // coordinates below update through XSignal::view, not an imperative solver.
        let sources = self
            .model
            .borrow()
            .points
            .iter()
            .filter(|point| point.source == PointSource::Free)
            .map(|point| (point.id, point.position))
            .collect::<Vec<_>>();
        {
            let _batch = Batch::use_batch("geometry-coordinate-sources");
            for (id, position) in sources {
                let signal = self.coordinate_signals.borrow()[&id].clone();
                signal.update(|old| (*old != Some(position)).then_some(Some(position)));
            }
        } // All synchronous derived branches have settled before invalidation.
        let mut missing = BTreeSet::new();
        {
            let signals = self.coordinate_signals.borrow();
            let mut model = self.model.borrow_mut();
            for point in &mut model.points {
                if matches!(point.source, PointSource::Intersection(_)) {
                    if let Some(position) = signals
                        .get(&point.id)
                        .and_then(|signal| signal.get_value_untracked())
                    {
                        point.position = position;
                        point.availability = PointAvailability::Available;
                    } else {
                        point.availability = PointAvailability::Missing;
                        missing.insert(point.id);
                    }
                }
            }
        }
        *self.pending_invalid_points.borrow_mut() = missing.clone();
        if !dragging {
            if !missing.is_empty() {
                self.prune_dependencies(missing);
                self.bind_intersections();
            }
            self.pending_invalid_points.borrow_mut().clear();
            self.computation_phase.set(ComputationPhase::Stable);
        }
        self.publish_previews();
    }

    fn rebuild_dependencies(&self) {
        let mut graph = DependencyGraph::default();
        for figure in self.figures.borrow().iter() {
            for point in figure.point_ids() {
                graph
                    .figures_by_point
                    .entry(*point)
                    .or_default()
                    .insert(figure.id());
            }
        }
        for point in &self.model.borrow().points {
            if let PointSource::Intersection(source) = point.source {
                for figure in [source.figures.first(), source.figures.second()] {
                    graph
                        .derived_points_by_figure
                        .entry(figure)
                        .or_default()
                        .insert(point.id);
                }
            }
        }
        for pair in self.intersections.borrow().keys() {
            for figure in [pair.first(), pair.second()] {
                graph
                    .intersections_by_figure
                    .entry(figure)
                    .or_default()
                    .insert(*pair);
            }
        }
        *self.dependencies.borrow_mut() = graph;
    }

    fn prune_dependencies(&self, mut deleted_points: BTreeSet<PointID>) {
        let point_ids = self
            .model
            .borrow()
            .points
            .iter()
            .map(|point| point.id)
            .collect::<BTreeSet<_>>();
        let figure_ids = self
            .figures
            .borrow()
            .iter()
            .map(|figure| figure.id())
            .collect::<BTreeSet<_>>();
        let graph = self.dependencies.borrow();
        // Explicit deletion may already have removed the root object. Its reverse
        // index still identifies every dependent generation.
        deleted_points.extend(
            graph
                .figures_by_point
                .keys()
                .filter(|id| !point_ids.contains(id))
                .copied(),
        );
        let mut deleted_figures = graph
            .derived_points_by_figure
            .keys()
            .filter(|id| !figure_ids.contains(id))
            .copied()
            .collect::<BTreeSet<_>>();
        for figure in self.figures.borrow().iter() {
            if figure.point_ids().iter().any(|id| !point_ids.contains(id)) {
                deleted_figures.insert(figure.id());
            }
        }
        loop {
            let before = (deleted_points.len(), deleted_figures.len());
            for point in deleted_points.clone() {
                if let Some(figures) = graph.figures_by_point.get(&point) {
                    deleted_figures.extend(figures);
                }
            }
            for figure in deleted_figures.clone() {
                if let Some(points) = graph.derived_points_by_figure.get(&figure) {
                    deleted_points.extend(points);
                }
            }
            if before == (deleted_points.len(), deleted_figures.len()) {
                break;
            }
        }
        drop(graph);
        if !deleted_points.is_empty() || !deleted_figures.is_empty() {
            let mut model = self.model.borrow_mut();
            model
                .points
                .retain(|point| !deleted_points.contains(&point.id));
            model.selected.retain(|id| !deleted_points.contains(id));
            self.figures
                .borrow_mut()
                .retain(|figure| !deleted_figures.contains(&figure.id()));
            self.coordinate_signals
                .borrow_mut()
                .retain(|id, _| !deleted_points.contains(id));
            self.intersections
                .borrow_mut()
                .retain(|pair, _| !deleted_figures.iter().any(|id| pair.contains(*id)));
        }
    }

    fn bind_intersections(&self) {
        let model = self.model.borrow();
        let figures = self.figures.borrow();
        let mut associated = figures
            .iter()
            .filter(|figure| {
                figure
                    .point_ids()
                    .iter()
                    .all(|id| model.selected.contains(id))
            })
            .map(|figure| figure.id())
            .collect::<Vec<_>>();
        associated.sort_unstable();
        self.associated_figures.set(associated.clone());
        let mut needed = BTreeSet::new();
        for (index, first) in associated.iter().enumerate() {
            for second in &associated[index + 1..] {
                if let Some(pair) = FigurePair::new(*first, *second) {
                    needed.insert(pair);
                }
            }
        }
        let derived = model
            .points
            .iter()
            .filter_map(|point| match point.source {
                PointSource::Intersection(source) => Some((point.id, source)),
                PointSource::Free => None,
            })
            .collect::<Vec<_>>();
        needed.extend(derived.iter().map(|(_, source)| source.figures));
        let ids = model
            .points
            .iter()
            .map(|point| point.id)
            .collect::<BTreeSet<_>>();
        let mut coordinates = self.coordinate_signals.borrow_mut();
        coordinates.retain(|id, _| ids.contains(id));
        let mut computations = self.intersections.borrow_mut();
        computations.retain(|pair, _| needed.contains(pair));
        for point in model
            .points
            .iter()
            .filter(|point| point.source == PointSource::Free)
        {
            coordinates
                .entry(point.id)
                .or_insert_with(|| XSignal::new("geometry-free-coordinate", Some(point.position)));
        }
        // Figure definitions are immutable and can only reference existing points,
        // so materialization/creation order gives an acyclic dependency graph.
        loop {
            let before = (coordinates.len(), computations.len());
            for pair in &needed {
                if computations.contains_key(pair) {
                    continue;
                }
                let Some(first) = figures.iter().find(|figure| figure.id() == pair.first()) else {
                    continue;
                };
                let Some(second) = figures.iter().find(|figure| figure.id() == pair.second())
                else {
                    continue;
                };
                let dependencies = first
                    .point_ids()
                    .iter()
                    .chain(second.point_ids())
                    .copied()
                    .collect::<BTreeSet<_>>();
                if !dependencies.iter().all(|id| coordinates.contains_key(id)) {
                    continue;
                }
                let values = dependencies
                    .iter()
                    .map(|id| (*id, coordinates[id].get_value_untracked()))
                    .collect::<PointCoordinates>();
                let inputs = XSignal::new("geometry-intersection-inputs", values);
                let mut subscriptions = Vec::new();
                for id in dependencies {
                    let inputs = inputs.clone();
                    subscriptions.push(coordinates[&id].add_subscriber(move |position| {
                        inputs.update(|old| {
                            if old.get(&id) == Some(&position) {
                                return None;
                            }
                            let mut values = old.clone();
                            values.insert(id, position);
                            Some(values)
                        });
                    }));
                }
                let slot_count = first.intersection_slot_count(second.as_ref());
                let first = first.clone_box();
                let second = second.clone_box();
                let result = inputs.view("geometry-intersection-result", move |points| {
                    let result = first.intersection(second.as_ref(), points);
                    assert_eq!(result.slots.len(), slot_count, "Intersection arity changed");
                    result
                });
                computations.insert(
                    *pair,
                    IntersectionSignals {
                        slot_count,
                        _inputs: inputs,
                        result,
                        _subscriptions: subscriptions,
                    },
                );
            }
            for (id, source) in &derived {
                if let std::collections::btree_map::Entry::Vacant(entry) = coordinates.entry(*id)
                    && let Some(pair) = computations.get(&source.figures)
                {
                    let index = source.index;
                    entry.insert(
                        pair.result
                            .view("geometry-derived-coordinate", move |result| {
                                result.at(index)
                            }),
                    );
                }
            }
            if before == (coordinates.len(), computations.len()) {
                break;
            }
        }
        *self.derived_points.borrow_mut() = derived
            .into_iter()
            .map(|(id, source)| (source, id))
            .collect();
        drop(computations);
        drop(coordinates);
        drop(figures);
        drop(model);
        self.rebuild_dependencies();
    }

    fn publish_previews(&self) {
        let selected = self
            .associated_figures
            .get_value_untracked()
            .into_iter()
            .collect::<BTreeSet<_>>();
        let materialized = self.derived_points.borrow();
        let mut previews = Vec::new();
        for (pair, signals) in self.intersections.borrow().iter() {
            if !selected.contains(&pair.first()) || !selected.contains(&pair.second()) {
                continue;
            }
            let result = signals.result.get_value_untracked();
            debug_assert_eq!(result.slots.len(), signals.slot_count);
            for (index, position) in result.slots.iter().enumerate() {
                let id = IntersectionID {
                    figures: *pair,
                    index: IntersectionIndex::new(index),
                };
                if let Some(position) = position
                    && !materialized.contains_key(&id)
                {
                    previews.push(IntersectionPreview {
                        id,
                        position: *position,
                    });
                }
            }
        }
        self.intersection_previews
            .update(|old| (*old != previews).then_some(previews));
    }

    pub(in crate::geometry2::ui) fn materialize(
        &self,
        source: IntersectionID,
        shift: bool,
    ) -> Option<PointID> {
        if let Some(id) = self.derived_points.borrow().get(&source) {
            return Some(*id);
        }
        let position = self
            .intersections
            .borrow()
            .get(&source.figures)?
            .result
            .get_value_untracked()
            .at(source.index)?;
        let mut id = None;
        self.update(|model| id = Some(model.add_derived(source, position, shift)));
        id
    }

    pub(in crate::geometry2::ui) fn click(&self, cursor: Position, shift: bool) {
        if self.model.borrow_mut().take_suppressed_click() {
            return;
        }
        let actual_distance = self
            .model
            .borrow()
            .nearest(cursor)
            .map(|point| point.position.distance(cursor));
        let preview = self
            .intersection_previews
            .get_value_untracked()
            .into_iter()
            .filter(|preview| preview.position.distance(cursor) <= 15.0)
            .min_by(|a, b| {
                a.position
                    .distance(cursor)
                    .total_cmp(&b.position.distance(cursor))
                    .then(a.id.cmp(&b.id))
            })
            .filter(|preview| {
                actual_distance.is_none_or(|distance| preview.position.distance(cursor) < distance)
            });
        if let Some(preview) = preview {
            self.materialize(preview.id, shift);
        } else {
            self.update(|model| model.click(cursor, shift));
        }
    }
}
