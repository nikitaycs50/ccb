package browse

// Dimensions holds pixel-perfect layout for the current terminal size.
type Dimensions struct {
	Width, Height           int
	FooterLines, BodyHeight   int
	InnerLeft, InnerRight   int // content width inside split pane columns
	ListVisible             int
	StatsLines, FileLines   int
}

func computeDimensions(width, height int, filtering bool) Dimensions {
	if width < 1 {
		width = 1
	}
	if height < 1 {
		height = 1
	}

	footerLines := 1
	if filtering {
		footerLines++
	}

	bodyHeight := height - footerLines
	if bodyHeight < 3 {
		bodyHeight = 3
	}

	// Split pane row: │ + left + │ + right + │  =>  innerLeft + innerRight + 3 = width
	innerTotal := width - 3
	if innerTotal < 2 {
		innerTotal = 2
	}
	leftInner := innerTotal * 45 / 100
	if leftInner < 1 {
		leftInner = 1
	}
	rightInner := innerTotal - leftInner
	if rightInner < 1 {
		rightInner = 1
		leftInner = innerTotal - 1
		if leftInner < 1 {
			leftInner = 1
		}
	}

	innerH := paneContentHeight(bodyHeight)
	listVisible := innerH - 1
	if listVisible > 2 {
		listVisible -= 2
	}
	if listVisible < 1 {
		listVisible = 1
	}

	statsLines := 8
	if bodyHeight < 12 {
		statsLines = bodyHeight / 2
		if statsLines < 4 {
			statsLines = 4
		}
	}
	fileLines := bodyHeight - statsLines
	if fileLines < 2 {
		fileLines = 2
		statsLines = bodyHeight - fileLines
		if statsLines < 3 {
			statsLines = 3
			fileLines = bodyHeight - statsLines
			if fileLines < 1 {
				fileLines = 1
			}
		}
	}

	return Dimensions{
		Width:       width,
		Height:      height,
		FooterLines: footerLines,
		BodyHeight:  bodyHeight,
		InnerLeft:   leftInner,
		InnerRight:  rightInner,
		ListVisible: listVisible,
		StatsLines:  statsLines,
		FileLines:   fileLines,
	}
}

// ComputeDimensionsForTest exposes layout math for unit tests.
func ComputeDimensionsForTest(width, height int, filtering bool) Dimensions {
	return computeDimensions(width, height, filtering)
}
